//! Reading a few aircraft out of a day archive that is only reachable by byte range.
//!
//! An adsb.lol day is one uncompressed tar with `heatmap/` (positions of everything each 10 s, see `heatmap`) and
//! `traces/<last two hex digits>/trace_full_<id>.json`, one contiguous run of ~10 MB per directory, directories
//! and files in no useful order. So: walk the few big heatmap entries, drop marks through the traces to learn
//! which directory is where, then walk only the directories that hold a wanted aircraft, skipping over the rest.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::model::format_icao;

pub trait RangeRead: Sync {
    fn size(&self) -> u64;
    /// Exactly `n` bytes from `off`; the caller stays within `size`.
    fn read(&self, off: u64, n: usize) -> Result<Vec<u8>>;
}

const BLOCK: u64 = 512;
/// Read per step of a walk: most traces are bigger, so a step usually costs one request per file.
const WALK_READ: usize = 16 << 10;
/// Read per step when looking for the next header from the middle of a file.
const SCAN_READ: usize = 64 << 10;
/// Give up finding a header after this much; no trace is anywhere near as big.
const SCAN_LIMIT: u64 = 2 << 20;
/// Spacing of the marks: under the size of the smallest directory, so that hardly any is missed.
const MARK_STEP: u64 = 6 << 20;
/// Real ones are about 18 MB and at most 1 to 2 MB. A header claiming more is damaged, and is refused before reading.
const MAX_HEATMAP: u64 = 200_000_000;
const MAX_TRACE: u64 = 50_000_000;

/// The aircraft wanted hold more than was allowed for them.
#[derive(Debug, thiserror::Error)]
#[error("their tracks need more than {:.2} GB", *.0 as f64 / 1e9)]
pub struct OverBudget(pub u64);

#[derive(Clone, Debug, PartialEq)]
struct Header {
    off: u64,
    name: String,
    size: u64,
}

impl Header {
    fn data(&self) -> u64 {
        self.off + BLOCK
    }

    fn next(&self) -> u64 {
        self.data() + self.size.div_ceil(BLOCK) * BLOCK
    }

    /// The trace directory this entry is in (`traces/3f/…`).
    fn dir(&self) -> Option<u8> {
        let hex = self.name.split_once("traces/")?.1.get(..2)?;
        u8::from_str_radix(hex, 16).ok()
    }

    /// `a1b23f` of `trace_full_a1b23f.json`.
    fn aircraft(&self) -> Option<&str> {
        self.name.rsplit_once("trace_full_")?.1.strip_suffix(".json")
    }

    /// 36 for `heatmap/36.bin.ttf`.
    fn half_hour(&self) -> Option<u32> {
        self.name.split_once("heatmap/")?.1.strip_suffix(".bin.ttf")?.parse().ok()
    }
}

/// A ustar header with a valid checksum.
fn parse(b: &[u8], off: u64) -> Option<Header> {
    if b.len() < BLOCK as usize || &b[257..262] != b"ustar" {
        return None;
    }
    let octal = |r: std::ops::Range<usize>| {
        let s = std::str::from_utf8(&b[r]).ok()?.trim_matches([' ', '\0']);
        if s.is_empty() { Some(0) } else { u64::from_str_radix(s, 8).ok() }
    };
    let sum: u64 = b[..BLOCK as usize].iter().enumerate().map(|(i, &x)| if (148..156).contains(&i) { 32 } else { u64::from(x) }).sum();
    if octal(148..156)? != sum {
        return None;
    }
    let end = b[..100].iter().position(|&c| c == 0).unwrap_or(100);
    Some(Header { off, name: std::str::from_utf8(&b[..end]).ok()?.to_string(), size: octal(124..136)? })
}

/// The first header at or after `off`, looking no further than `SCAN_LIMIT`.
fn next_header(r: &dyn RangeRead, off: u64) -> Result<Option<Header>> {
    let mut at = off.div_ceil(BLOCK) * BLOCK;
    let stop = r.size().min(at + SCAN_LIMIT);
    while at + BLOCK <= stop {
        let n = (stop - at).min(SCAN_READ as u64) as usize;
        let b = r.read(at, n)?;
        if let Some(h) = b.as_chunks::<{ BLOCK as usize }>().0.iter().enumerate().find_map(|(i, c)| parse(c, at + i as u64 * BLOCK)) {
            return Ok(Some(h));
        }
        at += n as u64;
    }
    Ok(None)
}

/// Headers in order from one known to be at `from`, up to `to` or the end of the archive. `f` gets each header and
/// the bytes already read after it, and returns `false` to stop.
fn walk(r: &dyn RangeRead, from: u64, to: u64, f: &mut dyn FnMut(&Header, &[u8]) -> Result<bool>) -> Result<()> {
    let (mut at, mut start, mut buf) = (from, 0u64, Vec::new());
    let to = to.min(r.size());
    while at + BLOCK <= to {
        let have = start + buf.len() as u64;
        if at < start || at + BLOCK > have {
            start = at;
            buf = r.read(at, ((r.size() - at) as usize).min(WALK_READ))?;
        }
        let i = (at - start) as usize;
        let b = &buf[i..];
        if b[..BLOCK as usize].iter().all(|&x| x == 0) {
            return Ok(());
        }
        let h = parse(b, at).with_context(|| format!("no tar header at byte {at}"))?;
        if !f(&h, &b[BLOCK as usize..])? {
            return Ok(());
        }
        at = h.next();
    }
    Ok(())
}

/// Where things are in one archive; worth keeping, since finding out takes hundreds of small reads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub size: u64,
    /// (half hour, offset of the data, bytes).
    pub heatmaps: Vec<(u32, u64, u64)>,
    /// Byte range holding the traces.
    pub traces: (u64, u64),
    /// Headers inside the traces and the directory each is in, ascending; empty until `add_marks`.
    pub marks: Vec<(u64, u8)>,
}

impl Layout {
    /// Find the heatmaps and the traces. Fails when the archive has no heatmaps.
    pub fn read(r: &dyn RangeRead) -> Result<Layout> {
        let mut l = Layout { size: r.size(), ..Layout::default() };
        let mut first = None;
        walk(r, 0, u64::MAX, &mut |h, _| {
            l.note(h)?;
            if h.dir().is_some() {
                first = Some(h.off);
            }
            Ok(first.is_none())
        })?;
        let start = first.context("the archive holds no traces")?;
        l.traces = (start, r.size());
        if l.heatmaps.is_empty() {
            // Traces come first: close in on their end, then read on from there.
            let (mut lo, mut hi) = (start, r.size());
            while hi - lo > 2 * SCAN_LIMIT {
                let mid = lo + (hi - lo) / 2;
                match next_header(r, mid)?.filter(|h| h.dir().is_some()) {
                    Some(h) if h.off < hi => lo = h.off,
                    _ => hi = mid,
                }
            }
            let mut end = None;
            walk(r, lo, u64::MAX, &mut |h, _| {
                if h.dir().is_none() {
                    end.get_or_insert(h.off);
                }
                l.note(h)?;
                Ok(true)
            })?;
            l.traces.1 = end.unwrap_or(r.size());
        }
        ensure!(!l.heatmaps.is_empty(), "the archive holds no replay snapshots");
        l.heatmaps.sort_unstable();
        Ok(l)
    }

    fn note(&mut self, h: &Header) -> Result<()> {
        if let Some(i) = h.half_hour() {
            ensure!(h.size <= MAX_HEATMAP, "{} claims {} bytes", h.name, h.size);
            self.heatmaps.push((i, h.data(), h.size));
        }
        Ok(())
    }

    pub fn heatmap(&self, half_hour: u32) -> Option<(u64, u64)> {
        self.heatmaps.iter().find(|h| h.0 == half_hour).map(|h| (h.1, h.2))
    }

    /// Learn which directory is where, `threads` reads at a time.
    pub fn add_marks(&mut self, r: &dyn RangeRead, threads: usize, progress: Told<'_>) -> Result<()> {
        let (a, b) = self.traces;
        let at: Vec<u64> = (0..).map(|i| a + i * MARK_STEP).take_while(|&o| o < b).collect();
        let found = parallel(&at, threads, |&o| next_header(r, o), progress)?;
        self.marks = found.into_iter().flatten().filter(|h| h.off < b).filter_map(|h| Some((h.off, h.dir()?))).collect();
        self.marks.sort_unstable();
        self.marks.dedup();
        ensure!(self.marks.first().is_some_and(|m| m.0 == a), "the start of the traces moved");
        Ok(())
    }

    /// The stretches between marks, each with the directories known to be at its two ends.
    fn stretches(&self) -> Vec<Stretch> {
        let ends = self.marks.iter().skip(1).map(|m| (m.0, Some(m.1))).chain([(self.traces.1, None)]);
        self.marks.iter().zip(ends).map(|(m, (to, next))| Stretch { from: m.0, to, first: m.1, next }).collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Stretch {
    from: u64,
    to: u64,
    first: u8,
    /// Directory at `to`, `None` at the end of the traces.
    next: Option<u8>,
}

/// Told (done, all) as items are done and a few times a second in between, on the thread that asked for them. An error,
/// such as that the person wants to stop, ends the work.
pub type Told<'a> = &'a mut dyn FnMut(usize, usize) -> Result<()>;

/// Longest time between two calls of a `Told`.
const TELL_EVERY: Duration = Duration::from_millis(250);

/// `f` over `items` on up to `threads` threads, results in order. The first error stops the rest.
pub fn parallel<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    f: impl Fn(&T) -> Result<R> + Sync,
    progress: Told<'_>,
) -> Result<Vec<R>> {
    let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let mut out: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    std::thread::scope(|s| {
        let (tx, rx) = channel();
        for _ in 0..threads.clamp(1, items.len().max(1)) {
            let (tx, f, next, stop) = (tx.clone(), &f, &next, &stop);
            s.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    if tx.send((i, f(item))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut done = 0;
        let halt = |_: &anyhow::Error| stop.store(true, Ordering::Relaxed);
        loop {
            match rx.recv_timeout(TELL_EVERY) {
                Ok((i, r)) => {
                    out[i] = Some(r.inspect_err(halt)?);
                    done += 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            progress(done, items.len()).inspect_err(halt)?;
        }
    })
    .and_then(|()| out.into_iter().map(|r| r.context("a download thread stopped")).collect())
}

/// Aircraft still to be found, by directory.
struct Wanted(Mutex<HashMap<u8, HashSet<String>>>);

impl Wanted {
    fn any(&self, dir: u8) -> bool {
        self.0.lock().unwrap().contains_key(&dir)
    }

    fn all_done(&self) -> bool {
        self.0.lock().unwrap().is_empty()
    }

    fn take(&self, dir: u8, id: &str) -> bool {
        let mut m = self.0.lock().unwrap();
        let Some(set) = m.get_mut(&dir) else { return false };
        let had = set.remove(id);
        if set.is_empty() {
            m.remove(&dir);
        }
        had
    }
}

/// Read the traces of `ids`, handing each file's name and bytes to `save` as it arrives. Returns the ids the
/// archive has no trace for. Stops with `OverBudget` before reading more than `budget` bytes of them.
pub fn read_traces(
    r: &dyn RangeRead,
    l: &Layout,
    ids: &HashSet<u32>,
    threads: usize,
    budget: u64,
    save: &(dyn Fn(&str, &[u8]) -> Result<()> + Sync),
    progress: Told<'_>,
) -> Result<Vec<String>> {
    let mut by_dir: HashMap<u8, HashSet<String>> = HashMap::new();
    for id in ids {
        by_dir.entry((id & 0xff) as u8).or_default().insert(format_icao(*id));
    }
    let wanted = Wanted(Mutex::new(by_dir));
    let marked: HashSet<u8> = l.marks.iter().map(|m| m.1).collect();
    let all = l.stretches();
    let taken = AtomicU64::new(0);
    let visit = |s: &Stretch| -> Result<()> {
        // A directory without a mark can start and end inside any stretch between two others.
        let unmarked = || s.next != Some(s.first) && wanted.0.lock().unwrap().keys().any(|d| !marked.contains(d));
        walk(r, s.from, s.to, &mut |h, after| {
            let Some(dir) = h.dir() else { return Ok(true) };
            if let Some(id) = h.aircraft().filter(|id| wanted.take(dir, id)) {
                ensure!(h.size <= MAX_TRACE, "{} claims {} bytes", h.name, h.size);
                if taken.fetch_add(h.size, Ordering::Relaxed) + h.size > budget {
                    return Err(OverBudget(budget).into());
                }
                let n = h.size as usize;
                let mut bytes = after[..after.len().min(n)].to_vec();
                if bytes.len() < n {
                    bytes.extend(r.read(h.data() + bytes.len() as u64, n - bytes.len())?);
                }
                save(&format!("trace_full_{id}.json"), &bytes)?;
            }
            Ok(wanted.any(dir) || s.next.is_some_and(|d| d != dir && wanted.any(d)) || unmarked())
        })
    };
    // Stretches that begin in a wanted directory, then the ones it may begin in, then wherever is left.
    let rounds: [&dyn Fn(&Stretch) -> bool; 3] = [
        &|s| wanted.any(s.first),
        &|s| s.next.is_some_and(|d| d != s.first && wanted.any(d)),
        &|s| s.next != Some(s.first) && !wanted.all_done(),
    ];
    for (i, pick) in rounds.iter().enumerate() {
        let todo: Vec<Stretch> = all.iter().filter(|s| pick(s)).copied().collect();
        let unmarked = wanted.0.lock().unwrap().keys().any(|d| !marked.contains(d));
        if todo.is_empty() || (i == 2 && !unmarked) {
            continue;
        }
        parallel(&todo, threads, visit, progress)?;
    }
    let left = wanted.0.into_inner().unwrap();
    Ok(left.into_values().flatten().collect())
}

/// An archive in memory, for tests.
pub struct InMemory(pub Vec<u8>);

impl RangeRead for InMemory {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read(&self, off: u64, n: usize) -> Result<Vec<u8>> {
        match self.0.get(off as usize..off as usize + n) {
            Some(b) => Ok(b.to_vec()),
            None => bail!("read past the end"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar(entries: &[(String, Vec<u8>)]) -> InMemory {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data) in entries {
            let mut h = tar::Header::new_ustar();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, name, &data[..]).unwrap();
        }
        InMemory(b.into_inner().unwrap())
    }

    /// Traces of varied sizes in 40 directories, about 40 MB.
    fn entries(heatmap_first: bool) -> Vec<(String, Vec<u8>)> {
        let heat: Vec<_> = (0..4u32).map(|i| (format!("./heatmap/{i:02}.bin.ttf"), vec![i as u8 + 1; 5_000_000])).collect();
        let mut v = Vec::new();
        for d in (0..40u32).map(|i| i * 77 % 256) {
            for k in 0..60u32 {
                let id = (k * 7919 % 65_536) << 8 | d;
                let tilde = if k % 9 == 0 { "~" } else { "" };
                v.push((format!("./traces/{d:02x}/trace_full_{tilde}{id:06x}.json"), vec![d as u8; 300 + (k as usize * 5171) % 40_000]));
            }
        }
        if heatmap_first { [heat, v].concat() } else { [v, heat].concat() }
    }

    fn check(heatmap_first: bool) {
        let files = entries(heatmap_first);
        let ar = tar(&files);
        let mut l = Layout::read(&ar).unwrap();
        assert_eq!(l.heatmaps.len(), 4);
        let (off, n) = l.heatmap(2).unwrap();
        assert_eq!(ar.read(off, n as usize).unwrap(), vec![3u8; 5_000_000]);
        l.add_marks(&ar, 4, &mut |_, _| Ok(())).unwrap();

        let name = |f: &str| f.rsplit_once('/').unwrap().1.to_string();
        let traces: Vec<_> = files.iter().filter(|f| f.0.contains("traces")).collect();
        let pick: Vec<_> = traces.iter().step_by(97).collect();
        let id = |f: &str| crate::adsb::model::parse_icao(name(f).trim_start_matches("trace_full_").trim_end_matches(".json")).unwrap();
        let mut ids: HashSet<u32> = pick.iter().map(|f| id(&f.0)).collect();
        ids.insert(0x00ff_ff01);
        let got = Mutex::new(HashMap::new());
        let save = |n: &str, b: &[u8]| {
            got.lock().unwrap().insert(n.to_string(), b.to_vec());
            Ok(())
        };
        let total = pick.iter().map(|f| f.1.len() as u64).sum::<u64>();
        let e = read_traces(&ar, &l, &ids, 4, total - 1, &|_, _| Ok(()), &mut |_, _| Ok(())).unwrap_err();
        assert!(e.is::<OverBudget>(), "{e:#}");
        let missing = read_traces(&ar, &l, &ids, 4, total, &save, &mut |_, _| Ok(())).unwrap();
        assert_eq!(missing, ["ffff01"]);
        let want: HashMap<_, _> = pick.iter().map(|f| (name(&f.0), f.1.clone())).collect();
        assert!(*got.lock().unwrap() == want, "heatmap first: {heatmap_first}");
    }

    #[test]
    fn finds_traces_whichever_part_comes_first() {
        check(true);
        check(false);
    }

    #[test]
    fn an_archive_without_snapshots_is_refused() {
        let only: Vec<_> = entries(true).into_iter().filter(|f| f.0.contains("traces")).take(50).collect();
        assert!(Layout::read(&tar(&only)).unwrap_err().to_string().contains("no replay snapshots"));
    }

    #[test]
    fn an_impossible_size_is_refused_before_reading() {
        let h = |name: &str, size| Header { off: 0, name: name.into(), size };
        let mut l = Layout::default();
        l.note(&h("./heatmap/03.bin.ttf", 18_000_000)).unwrap();
        assert!(l.note(&h("./heatmap/04.bin.ttf", 1 << 33)).is_err());
        assert_eq!(l.heatmaps.len(), 1);
    }

    #[test]
    fn a_failed_read_is_an_error() {
        let r = parallel(&[1, 2, 3], 2, |&i| if i == 2 { bail!("lost") } else { Ok(i) }, &mut |_, _| Ok(()));
        assert!(r.is_err());
        let slow = |_: &i32| {
            std::thread::sleep(Duration::from_millis(600));
            Ok(())
        };
        let mut calls = 0;
        let stopped = parallel(&[1; 50], 2, slow, &mut |done, _| {
            calls += 1;
            if done == 0 && calls > 1 { bail!("stop") } else { Ok(()) }
        });
        assert_eq!(stopped.unwrap_err().to_string(), "stop", "asked while nothing had arrived");
        assert_eq!(parallel(&[1, 2, 3], 2, |&i| Ok(i * 2), &mut |_, _| Ok(())).unwrap(), [2, 4, 6]);
    }
}
