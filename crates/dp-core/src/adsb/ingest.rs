//! Streaming day ingest: tar reader thread → rayon per-trace parse/clean → single writer (bucketed spill)
//! → `finalize`. Layout and schema: docs/DATA.md.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::Instant;

use anyhow::Context;
use rayon::prelude::*;

use super::clean::{CleanParams, CleanStats, clean_trace};
use super::coverage::{CovKey, CovVal, CoverageAgg, aircraft_coverage};
use super::finalize::{Spilled, finalize};
use super::manifest::{LICENCE, Manifest, civil_date, day_dir, points_bucket};
use super::model::{CleanTrack, engine_code, parse_icao};
use super::neighbour::{OffKey, OffsetAgg, trace_offsets};
use super::pieces::{Piece, cut_pieces};
use super::schema::{self, PointRow, SegRow, points_schema, segments_schema};
use super::source::{Archive, TraceFile};
use super::spill::BucketSpill;
use super::trace::parse_trace;
use super::typedb::{Classification, TypeDb};
use crate::files::WorkDir;

#[derive(Clone, Debug)]
pub struct IngestOptions {
    pub typedb_dir: Option<PathBuf>,
    pub clean: CleanParams,
    /// Trace files handed to rayon per batch; bounds in-flight memory.
    pub batch_files: usize,
    /// Midnight (UTC, unix s) of the day the archive should hold; without one, that of its first aircraft.
    pub day0: Option<f64>,
    pub zstd_level: i32,
    /// Buckets sorted and written concurrently at the end; each holds one bucket in memory.
    pub finalize_threads: usize,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            typedb_dir: default_typedb_dir(),
            clean: CleanParams::default(),
            batch_files: 512,
            day0: None,
            zstd_level: 6,
            finalize_threads: 4,
        }
    }
}

/// `$DP_TYPEDB`, else `./data/typedb` when it exists.
pub fn default_typedb_dir() -> Option<PathBuf> {
    std::env::var_os("DP_TYPEDB").map(PathBuf::from).or_else(|| {
        let p = PathBuf::from("data/typedb");
        p.is_dir().then_some(p)
    })
}

struct Processed {
    day0: f64,
    cls: Classification,
    tracks: Vec<CleanTrack>,
    pieces: Vec<Piece>,
    cov: Vec<(CovKey, CovVal)>,
    offsets: Vec<(OffKey, f32)>,
    stats: CleanStats,
}

fn process(f: &TraceFile, db: &TypeDb, p: &CleanParams) -> anyhow::Result<Processed> {
    let raw = parse_trace(&f.bytes).with_context(|| f.name.clone())?;
    let icao = parse_icao(&raw.icao).with_context(|| format!("{}: bad icao {:?}", f.name, raw.icao))?;
    let cls = db.classify(icao, raw.t.as_deref(), raw.category());
    let day0 = (raw.timestamp / 86_400.0).floor() * 86_400.0;
    if cls.non_aircraft {
        let stats = CleanStats { points_in: raw.trace.len() as u64, ..CleanStats::default() };
        let (tracks, pieces, cov, offsets) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        return Ok(Processed { day0, cls, tracks, pieces, cov, offsets, stats });
    }
    let (tracks, stats) = clean_trace(&raw, icao, cls.type_code.clone(), cls.engine, p);
    let pieces = tracks.iter().flat_map(|t| cut_pieces(t, day0)).collect();
    let cov = aircraft_coverage(&tracks, day0);
    let offsets = trace_offsets(&raw, day0);
    Ok(Processed { day0, cls, tracks, pieces, cov, offsets, stats })
}

struct Writer {
    points: BucketSpill<PointRow>,
    segments: BucketSpill<SegRow>,
    coverage: CoverageAgg,
    offsets: OffsetAgg,
    clean: CleanStats,
    mf: Manifest,
    day0: Option<f64>,
    /// Aircraft traces of `day0`.
    same_day: u64,
    alt_counts: [u64; 4],
}

impl Writer {
    fn absorb(&mut self, pr: Processed) -> anyhow::Result<()> {
        // A tower says nothing about the day the aircraft flew on.
        let other = if pr.cls.non_aircraft { self.day0.is_some_and(|d| d != pr.day0) } else { *self.day0.get_or_insert(pr.day0) != pr.day0 };
        if other {
            self.mf.other_day_traces += 1;
            return Ok(());
        }
        self.clean.add(&pr.stats);
        if pr.cls.non_aircraft {
            self.mf.non_aircraft_traces += 1;
            return Ok(());
        }
        self.same_day += 1;
        self.offsets.add(&pr.offsets);
        if pr.tracks.is_empty() {
            return Ok(());
        }
        self.mf.aircraft += 1;
        *self.mf.aircraft_by_engine.entry(format!("{:?}", pr.cls.engine)).or_default() += 1;
        for tr in pr.tracks {
            for p in tr.points {
                self.alt_counts[p.alt_source as usize] += 1;
                self.points.push(points_bucket(tr.icao), PointRow { icao: tr.icao, track_no: tr.track_no, p })?;
            }
        }
        let type_code: Option<Arc<str>> = pr.cls.type_code.as_deref().map(Arc::from);
        let (engine, engine_source) = (engine_code(pr.cls.engine), pr.cls.source as u8);
        for piece in pr.pieces {
            let hour = i64::from(piece.hour);
            self.segments.push(hour, SegRow { piece, engine, engine_source, type_code: type_code.clone() })?;
        }
        self.coverage.add_aircraft(&pr.cov);
        Ok(())
    }
}

/// The archive itself is at fault, and not the disk, the store or the type tables: fetching it again may help.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("the archive is damaged")]
pub struct BadArchive;

/// Ingest one adsb.lol day (split tar parts, single tar, or extracted trace dir) into `out/date=YYYY-MM-DD/`.
pub fn ingest_day(archive: &Path, out: &Path, opts: &IngestOptions) -> anyhow::Result<Manifest> {
    let started = Instant::now();
    let db = match &opts.typedb_dir {
        Some(d) => TypeDb::load_dir(d)?,
        None => TypeDb::default(),
    };
    let arc = Archive::open(archive)?;
    let work = WorkDir::claim(out, ".ingest-").with_context(|| format!("creating a folder in {}", out.display()))?;
    let tmp = work.path();
    let mut w = Writer {
        points: BucketSpill::new(tmp, "points", points_schema(), schema::points_batch),
        segments: BucketSpill::new(tmp, "segments", segments_schema(), schema::segments_batch),
        coverage: CoverageAgg::default(),
        offsets: OffsetAgg::default(),
        clean: CleanStats::default(),
        mf: Manifest::default(),
        day0: opts.day0,
        same_day: 0,
        alt_counts: [0; 4],
    };
    let (tx, rx) = sync_channel::<Vec<TraceFile>>(2);
    let (arc_ref, batch_files) = (&arc, opts.batch_files.max(1));
    let src_stats = std::thread::scope(|s| -> anyhow::Result<_> {
        let reader = s.spawn(move || {
            let mut batch = Vec::with_capacity(batch_files);
            let st = arc_ref.for_each(|f| {
                batch.push(f);
                if batch.len() >= batch_files {
                    return Ok(tx.send(std::mem::take(&mut batch)).is_ok());
                }
                Ok(true)
            });
            if !batch.is_empty() {
                let _ = tx.send(batch);
            }
            drop(tx);
            st
        });
        for batch in rx {
            let results: Vec<_> = batch.par_iter().map(|f| process(f, &db, &opts.clean)).collect();
            drop(batch);
            for r in results {
                match r {
                    Ok(pr) => w.absorb(pr)?,
                    Err(_) => w.mf.parse_errors += 1,
                }
            }
        }
        reader.join().map_err(|_| anyhow::anyhow!("archive reader panicked")).and_then(|r| r).context(BadArchive)
    })?;
    let Some(day0) = w.day0.filter(|_| w.same_day > 0 || w.mf.other_day_traces > 0 || w.mf.non_aircraft_traces > 0) else {
        return Err(anyhow::anyhow!("no readable traces in {}", archive.display()).context(BadArchive));
    };
    // Else a stray trace would put a near-empty day in the place of a good one.
    anyhow::ensure!(
        w.same_day >= w.mf.other_day_traces,
        "{} of the traces in {} are from another day than {}, and only {} from it",
        w.mf.other_day_traces,
        archive.display(),
        civil_date(day0),
        w.same_day
    );
    let mut mf = std::mem::take(&mut w.mf);
    mf.record_stats(&src_stats, &w.clean, &opts.clean);
    mf.schema = schema::SCHEMA_VERSION.into();
    mf.tool_version = env!("CARGO_PKG_VERSION").into();
    mf.licence = LICENCE.into();
    mf.archive = match &arc {
        Archive::Tar(p) | Archive::TraceDir(p) if p.len() <= 8 => p.iter().map(|x| x.display().to_string()).collect(),
        _ => vec![archive.display().to_string()],
    };
    mf.date = civil_date(day0);
    mf.day0 = day0;
    mf.typedb_files = db.files.iter().map(|p| p.display().to_string()).collect();
    (mf.typedb_types, mf.typedb_registry) = (db.types.len(), db.registry.len());
    drop(db);

    mf.phase_s.insert("stream".into(), started.elapsed().as_secs_f64());
    let stage = tmp.join("stage");
    let spilled = Spilled {
        points: w.points,
        segments: w.segments,
        coverage: w.coverage,
        offsets: w.offsets,
        alt_counts: w.alt_counts,
    };
    finalize(spilled, day0, &stage, opts, &mut mf)?;
    mf.elapsed_s = started.elapsed().as_secs_f64();
    std::fs::write(stage.join("manifest.json"), serde_json::to_vec_pretty(&mf)?)?;

    // Otherwise a power cut soon after can leave blank files under the final name.
    crate::files::sync_all(&stage)?;
    let final_dir = day_dir(out, &mf.date);
    if final_dir.exists() {
        crate::files::remove_dir_all(&final_dir)?;
    }
    crate::files::rename(&stage, &final_dir)?;
    Ok(mf)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The archive is deleted when it is at fault, so nothing else may look like that.
    #[test]
    fn a_damaged_archive_is_told_from_a_store_that_cannot_be_written() {
        let dir = tempfile::tempdir().unwrap();
        let (tar, store) = (dir.path().join("a.tar.aa"), dir.path().join("store"));
        std::fs::write(&tar, vec![0x55; 5000]).unwrap();
        let opts = IngestOptions { typedb_dir: None, ..IngestOptions::default() };
        let e = ingest_day(&tar, &store, &opts).unwrap_err();
        assert!(e.is::<BadArchive>(), "{e:#}");
        std::fs::remove_dir_all(&store).unwrap();
        std::fs::write(&store, "in the way").unwrap();
        let e = ingest_day(&tar, &store, &opts).unwrap_err();
        assert!(!e.is::<BadArchive>(), "{e:#}");
    }
}
