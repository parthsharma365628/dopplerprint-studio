//! Recording time from the file itself: the MP4/M4A/MOV `mvhd` creation_time, else a date tag
//! (ID3 TDRC, Vorbis DATE, iTunes ©day, RIFF ICRD) that carries a time and a UTC offset. WAV files from field
//! recorders have it in the comment an AudioMoth writes, or in the `bext` chunk, which has no zone.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey, Tag};
use symphonia::core::probe::Hint;

use super::when::{InstantError, fmt_utc, parse_instant};

/// Seconds from 1904-01-01 (QuickTime epoch) to 1970-01-01.
const MAC_EPOCH: u64 = 2_082_844_800;

#[derive(Clone, Debug, PartialEq)]
pub enum FileTime {
    /// UNIX seconds, and where in the file it came from.
    Found(f64, String),
    /// The same, from a device known to write when the recording started. Others may write when it stopped.
    Started(f64, String),
    /// A date-time without a UTC offset, verbatim.
    NoZone(String),
    Unknown,
}

pub fn recording_time(path: &Path) -> FileTime {
    if let Some(t) = mp4_creation_time(path) {
        return FileTime::Found(t, "MP4 creation_time".into());
    }
    let mut no_zone = None;
    let tags = tags(path);
    // First, whatever the order: a known start says more than a date.
    if let Some(t) = tags.iter().filter_map(|w| audiomoth(&w.value)).find(|t| plausible(*t)) {
        return FileTime::Started(t, "AudioMoth comment".into());
    }
    for Written { date, key, value } in tags {
        if !date {
            continue;
        }
        match parse_instant(&value) {
            Ok(t) if plausible(t) => return FileTime::Found(t, format!("{key} tag")),
            Err(InstantError::NoZone) => no_zone = no_zone.or(Some(value)),
            _ => {}
        }
    }
    no_zone.or_else(|| wav_origination(path)).map_or(FileTime::Unknown, FileTime::NoZone)
}

/// A date and time without a zone as the clock showed it, `2026-05-14T10:02:00`, if it is one.
pub fn wall_clock(raw: &str) -> Option<String> {
    let t = parse_instant(&format!("{}Z", raw.trim())).ok().filter(|t| plausible(*t))?;
    Some(fmt_utc(t).trim_end_matches(" UTC").replacen(' ', "T", 1))
}

/// "Recorded at 19:17:30 08/04/2024 (UTC-5) by AudioMoth 24F3…": day first, and the moment recording started.
fn audiomoth(comment: &str) -> Option<f64> {
    let (when, _) = comment.trim().strip_prefix("Recorded at ")?.split_once(" by AudioMoth")?;
    let mut p = when.split_whitespace();
    let (time, date, zone) = (p.next()?, p.next()?, p.next()?.trim_matches(['(', ')']));
    let [d, m, y] = date.split('/').collect::<Vec<_>>()[..] else { return None };
    parse_instant(&format!("{y}-{m}-{d}T{time} {zone}")).ok()
}

/// Date and time of the `bext` chunk of a broadcast WAV file, which most field recorders write.
fn wav_origination(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    if !matches!(&head[..4], b"RIFF" | b"RF64") || &head[8..] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    for _ in 0..4096 {
        if at + 8 > len {
            return None;
        }
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h).ok()?;
        let size = u32::from_le_bytes(h[4..].try_into().ok()?) as u64;
        if &h[..4] == b"bext" && size >= 338 {
            // Description 256, originator 32, reference 32; then the date 10 and the time 8.
            f.seek(SeekFrom::Start(at + 8 + 320)).ok()?;
            let mut v = [0u8; 18];
            f.read_exact(&mut v).ok()?;
            let part = |b: &[u8]| Some(std::str::from_utf8(b).ok()?.replace(|c: char| !c.is_ascii_digit(), "-"));
            let raw = format!("{} {}", part(&v[..10])?, part(&v[10..])?.replace('-', ":"));
            if wall_clock(&raw).is_some() {
                return Some(raw);
            }
        }
        at += 8 + size + size % 2;
    }
    None
}

fn plausible(t: f64) -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(f64::MAX, |d| d.as_secs_f64());
    t > 1_262_304_000.0 && t < now + 86_400.0
}

/// A tag that may say when: a date, or a comment.
struct Written {
    date: bool,
    key: String,
    value: String,
}

const DATE_KEYS: [&str; 5] = ["creation_time", "TDRC", "ICRD", "DATE", "date"];

fn tags(path: &Path) -> Vec<Written> {
    let Ok(file) = File::open(path) else { return Vec::new() };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let Ok(mut probed) =
        symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
    else {
        return Vec::new();
    };
    let mut tags: Vec<Tag> = probed.metadata.get().and_then(|m| m.current().map(|r| r.tags().to_vec())).unwrap_or_default();
    tags.extend(probed.format.metadata().current().map(|r| r.tags().to_vec()).unwrap_or_default());
    tags.into_iter()
        .filter_map(|t| {
            let date = matches!(t.std_key, Some(StandardTagKey::Date | StandardTagKey::OriginalDate | StandardTagKey::EncodingDate))
                || DATE_KEYS.contains(&t.key.as_str());
            (date || t.std_key == Some(StandardTagKey::Comment) || t.key == "ICMT").then(|| Written { date, key: t.key.clone(), value: t.value.to_string() })
        })
        .collect()
}

/// `moov/mvhd` creation time, when set and plausible.
pub fn mp4_creation_time(path: &Path) -> Option<f64> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let (moov, moov_len) = find_box(&mut f, 0, len, b"moov")?;
    let (mvhd, _) = find_box(&mut f, moov, moov + moov_len, b"mvhd")?;
    f.seek(SeekFrom::Start(mvhd)).ok()?;
    let mut v = [0u8; 12];
    f.read_exact(&mut v).ok()?;
    let ct = if v[0] == 1 { u64::from_be_bytes(v[4..12].try_into().ok()?) } else { u32::from_be_bytes(v[4..8].try_into().ok()?) as u64 };
    let t = ct.checked_sub(MAC_EPOCH)? as f64;
    plausible(t).then_some(t)
}

/// Payload offset and length of the first `kind` box among the boxes in `[start, end)`.
fn find_box(f: &mut File, start: u64, end: u64, kind: &[u8; 4]) -> Option<(u64, u64)> {
    let mut at = start;
    for _ in 0..4096 {
        if at + 8 > end {
            return None;
        }
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let (mut size, mut header) = (u32::from_be_bytes(h[..4].try_into().ok()?) as u64, 8);
        if size == 1 {
            f.read_exact(&mut h[8..16]).ok()?;
            size = u64::from_be_bytes(h[8..16].try_into().ok()?);
            header = 16;
        } else if size == 0 {
            size = end - at;
        }
        if size < header || at + size > end {
            return None;
        }
        if &h[4..8] == kind {
            return Some((at + header, size - header));
        }
        at += size;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        [&((payload.len() + 8) as u32).to_be_bytes()[..], kind, payload].concat()
    }

    /// A phone recording that says it was made at `t`.
    fn memo(t: u64) -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[4..8].copy_from_slice(&((t + MAC_EPOCH) as u32).to_be_bytes());
        [bx(b"ftyp", b"M4A \0\0\0\0"), bx(b"mdat", &[0; 64]), bx(b"moov", &[bx(b"trak", &[0; 8]), bx(b"mvhd", &mvhd)].concat())].concat()
    }

    #[test]
    fn a_file_from_the_future_asks_for_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("memo.m4a");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let req = super::super::LocateRequest { audio: p.clone(), days: 7, ..Default::default() };
        let start = |t| {
            std::fs::write(&p, memo(t)).unwrap();
            super::super::inputs::given_start(&req).map(|_| ()).map_err(|e| e.0)
        };
        assert_eq!(start(now - 60), Ok(()));
        let said = start(now + 12 * 3600).unwrap_err();
        assert!(said.contains("in the future") && said.contains("add --start"), "{said}");
        assert_eq!(super::super::look::saved(&p), None, "nor does the page fill it in");
        // The same for a device that writes the start.
        let civil = fmt_utc(now as f64 + 12.0 * 3600.0);
        let (y, m, d, time) = (&civil[..4], &civil[5..7], &civil[8..10], &civil[11..19]);
        let note = format!("Recorded at {time} {d}/{m}/{y} (UTC) by AudioMoth 24F3190361DA5BA7");
        let f = wav(&[(b"LIST", [b"INFOICMT".to_vec(), (note.len() as u32).to_le_bytes().to_vec(), note.into_bytes(), vec![0]].concat())]);
        assert!(matches!(recording_time(f.path()), FileTime::Started(..)));
        let req = super::super::LocateRequest { audio: f.path().into(), ..Default::default() };
        assert!(super::super::inputs::given_start(&req).is_err_and(|e| e.0.contains("in the future")));
    }

    #[test]
    fn mvhd_creation_time() {
        let t: u64 = 1_778_778_120;
        let file = memo(t);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("memo.m4a");
        std::fs::write(&p, &file).unwrap();
        assert_eq!(mp4_creation_time(&p), Some(t as f64));
        std::fs::write(&p, &file[..file.len() - 20]).unwrap();
        assert_eq!(mp4_creation_time(&p), None);
    }

    #[test]
    fn plain_wav_has_no_time() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        (0..800).for_each(|_| w.write_sample(0i16).unwrap());
        w.finalize().unwrap();
        assert_eq!(recording_time(&p), FileTime::Unknown);
    }

    /// A WAV file of silence with `chunks` ahead of the sound, as recorders write it.
    fn wav(chunks: &[(&[u8; 4], Vec<u8>)]) -> tempfile::NamedTempFile {
        let chunk = |kind: &[u8; 4], v: &[u8]| [&kind[..], &(v.len() as u32).to_le_bytes(), v, &vec![0; v.len() % 2]].concat();
        let fmt = [&1u16.to_le_bytes()[..], &1u16.to_le_bytes(), &8000u32.to_le_bytes(), &16000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()].concat();
        let mut body = [b"WAVE".to_vec(), chunk(b"fmt ", &fmt)].concat();
        chunks.iter().for_each(|(k, v)| body.extend(chunk(k, v)));
        body.extend(chunk(b"data", &[0; 1600]));
        let f = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
        std::fs::write(f.path(), chunk(b"RIFF", &body)).unwrap();
        f
    }

    #[test]
    fn audiomoth_comment_gives_the_start() {
        let note = |s: &str| [b"INFOICMT".to_vec(), (s.len() as u32).to_le_bytes().to_vec(), s.as_bytes().to_vec(), vec![0; s.len() % 2]].concat();
        let f = wav(&[(b"LIST", note("Recorded at 13:17:30 08/04/2024 (UTC-5) by AudioMoth 24F3190361DA5BA7 at medium gain while battery was 4.2V."))]);
        // 8 April, day first, not 4 August.
        assert_eq!(recording_time(f.path()), FileTime::Started(1_712_600_250.0, "AudioMoth comment".into()));
        assert_eq!(audiomoth("Recorded at 13:17:30.250 08/04/2024 (UTC+5:30) by AudioMoth 24F3"), Some(1_712_562_450.25));
        assert_eq!(audiomoth("Recorded at 18:17:30 08/04/2024 (UTC) by AudioMoth 24F3"), Some(1_712_600_250.0));
        let other = wav(&[(b"LIST", note("Recorded at 13:17:30 08/04/2024 by my phone"))]);
        assert_eq!(recording_time(other.path()), FileTime::Unknown);
    }

    #[test]
    fn broadcast_wav_time_has_no_zone() {
        let bext = |when: &str| [vec![0; 320], when.as_bytes().to_vec(), vec![0; 264]].concat();
        let f = wav(&[(b"bext", bext("2024-04-0813:17:30"))]);
        assert_eq!(recording_time(f.path()), FileTime::NoZone("2024-04-08 13:17:30".into()));
        // Some write other marks between the numbers.
        let f = wav(&[(b"bext", bext("2024:04:0813-17-30"))]);
        assert_eq!(recording_time(f.path()), FileTime::NoZone("2024-04-08 13:17:30".into()));
        // A chunk cut short must not borrow a time from what follows it, and a later one still counts.
        let after = [vec![b' '; 312], b"2024-04-0813:17:30".to_vec(), vec![0; 40]].concat();
        assert_eq!(recording_time(wav(&[(b"bext", vec![0; 0]), (b"junk", after)]).path()), FileTime::Unknown);
        let f = wav(&[(b"bext", vec![0; 602]), (b"bext", bext("2024-04-0813:17:30"))]);
        assert_eq!(recording_time(f.path()), FileTime::NoZone("2024-04-08 13:17:30".into()));
        let unset = wav(&[(b"bext", [vec![0; 338], vec![0; 264]].concat())]);
        assert_eq!(recording_time(unset.path()), FileTime::Unknown);
    }

    #[test]
    fn wall_clock_times() {
        assert_eq!(wall_clock("2024-04-08 13:17"), Some("2024-04-08T13:17:00".into()));
        assert_eq!(wall_clock("2024"), None);
        assert_eq!(wall_clock("1980-01-01 00:00:00"), None, "a clock that was never set");
    }
}
