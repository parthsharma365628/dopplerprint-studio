use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, bail, ensure};
use symphonia::core::codecs::{CODEC_TYPE_NULL, CODEC_TYPE_OPUS, CodecParameters};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use super::Audio;
use super::packet::{Decoded, Mix, PacketDecoder};
use super::priming::leading_trim;
use super::resample::{Decimator, decimation_factor};

/// Container facts as declared, before any resampling. A 44.1 kHz file labelled 48 kHz is still reported as 48 kHz.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AudioInfo {
    pub sample_rate: u32,
    pub channels: usize,
    pub n_frames: Option<u64>,
    pub codec: String,
    /// Packets the decoder rejected as corrupt and skipped.
    pub skipped_packets: usize,
    /// Encoder delay removed from the start (AAC priming, Opus pre-skip), in samples at `sample_rate`.
    #[serde(default)]
    pub trimmed_samples: u64,
    /// Damage kept the file from being read to its end.
    #[serde(default)]
    pub cut_short: bool,
    /// Its times jump by more than silence was put in for.
    pub jumped: bool,
}

impl AudioInfo {
    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string(self)?)
    }
}

/// Size and type, the least a box in an MP4 can be.
const BOX_HEAD: u64 = 8;

/// An MP4 or M4A the way the reader can take it, anything else as it is. The reader refuses a file with a few stray bytes after
/// its last box, which are left out, and one with padding before its `ftyp` box, so those two are read in the other order.
/// Everything else stays where the file's own offsets say it is.
fn boxes_only(mut file: File) -> std::io::Result<Box<dyn MediaSource>> {
    let len = file.metadata()?.len();
    // A WAV that may pass 4 GB. The rest of it reads like any WAV whose length isn't known.
    let mut name = [0; 4];
    if file.read_exact(&mut name).is_ok() && [b"RF64", b"BW64"].contains(&&name) {
        let rest = LongWav { file, at: 0 };
        return Ok(Box::new(rest));
    }
    let (mut at, mut mp4) = (0, false);
    let (mut padding, mut ftyp, mut pieces) = (0, 0, false);
    // A box that is cut short is left for the reader to judge.
    while len - at >= BOX_HEAD {
        let mut head = [0; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head[..(len - at).min(16) as usize])?;
        // Only padding may come before the box that says what the file is.
        let first = !mp4 && &head[4..8] == b"ftyp";
        mp4 |= first;
        if !mp4 && ![b"free", b"skip", b"wide", b"styp"].contains(&head[4..8].try_into().unwrap()) {
            break;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => len - at,
            // The size follows the type, so such a box has 16 bytes at least; 0 ends the walk.
            1 => Some(u64::from_be_bytes([head[8], head[9], head[10], head[11], head[12], head[13], head[14], head[15]]))
                .filter(|n| *n >= 16)
                .unwrap_or(0),
            n => u64::from(n),
        };
        if size < BOX_HEAD || size > len - at {
            break;
        }
        if first {
            (padding, ftyp) = (at, size);
        }
        pieces |= mp4 && &head[4..8] == b"moof";
        at += size;
    }
    file.seek(SeekFrom::Start(0))?;
    // One made of pieces is written that way so that a crash costs no more than the last of them.
    let whole = if mp4 && (pieces || len - at < BOX_HEAD) { at } else { len };
    Ok(if whole < len || padding > 0 && ftyp > 0 { Box::new(Boxes { file, len: whole, at: 0, padding, ftyp }) } else { Box::new(file) })
}

/// An RF64 or BW64 file, which starts as `RIFF` to the reader.
struct LongWav {
    file: File,
    at: u64,
}

impl Read for LongWav {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.seek(SeekFrom::Start(self.at)).and_then(|_| self.file.read(buf))?;
        for (i, b) in buf[..n].iter_mut().enumerate().take(4usize.saturating_sub(self.at as usize)) {
            *b = b"RIFF"[self.at as usize + i];
        }
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for LongWav {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let to = if let SeekFrom::Current(d) = to { SeekFrom::Start(self.at.checked_add_signed(d).ok_or(ErrorKind::InvalidInput)?) } else { to };
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

impl MediaSource for LongWav {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.file.metadata().ok().map(|m| m.len())
    }
}

/// The first `len` bytes of a file, with the `ftyp` bytes that come after `padding` read before it.
struct Boxes {
    file: File,
    len: u64,
    at: u64,
    padding: u64,
    ftyp: u64,
}

impl Read for Boxes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // Where this byte is in the file, and up to where the bytes after it follow on.
        let (from, end) = match self.at {
            at if at < self.ftyp => (self.padding + at, self.ftyp),
            at if at < self.ftyp + self.padding => (at - self.ftyp, self.ftyp + self.padding),
            at => (at, self.len),
        };
        self.file.seek(SeekFrom::Start(from))?;
        let n = (&mut self.file).take(end.saturating_sub(self.at)).read(buf)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Boxes {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        }
        .ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

impl MediaSource for Boxes {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

type Opened = (Box<dyn FormatReader>, u32, CodecParameters);

fn open(path: &Path) -> anyhow::Result<Opened> {
    let file = || File::open(path).with_context(|| format!("open {}", path.display()));
    let mut kind = [0; 4];
    let read = file()?.read_exact(&mut kind);
    let first = guarded(|| read_as(path, boxes_only(file()?)?));
    // These readers look at the end of the file first, and fail when it was cut off. Read from the front, all that is there can be used.
    if first.is_err() && read.is_ok() && [*b"OggS", *b"caff", [0x1A, 0x45, 0xDF, 0xA3]].contains(&kind) {
        return guarded(|| read_as(path, Box::new(ReadOnlySource::new(file()?)))).or(first);
    }
    first
}

fn read_as(path: &Path, source: Box<dyn MediaSource>) -> anyhow::Result<Opened> {
    let mss = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let fmt_opts = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &fmt_opts, &MetadataOptions::default())
        .map_err(|e| anyhow::Error::from(e).context(unreadable(path)))?;
    let reader = probed.format;
    let track = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .context("there is no sound in this file, or only of a kind that isn't supported. Exporting it as WAV may help")?;
    let (id, params) = (track.id, track.codec_params.clone());
    Ok((reader, id, params))
}

/// Why a file couldn't be opened, as far as that can be told.
fn unreadable(path: &Path) -> &'static str {
    let mut all = Vec::new();
    let _ = File::open(path).and_then(|f| f.take(1 << 20).read_to_end(&mut all));
    if all.is_empty() {
        "the file is empty"
    } else if all.get(4..8) == Some(b"ftyp") && !has_index(path).unwrap_or(true) {
        "the recording was cut short: its index, which an M4A or MP4 file has at the end, is missing. Copy or export it again from the device it was made with"
    } else {
        "this file can't be read as sound: it is damaged, or of a kind that isn't supported. Exporting it as WAV may help"
    }
}

/// Whether an MP4 has a `moov` box, without which nobody can tell where its sound is.
fn has_index(path: &Path) -> std::io::Result<bool> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    Ok(super::priming::children(&mut f, 0, len).iter().any(|b| &b.0 == b"moov" && b.2 <= len))
}

fn info_of(params: &CodecParameters) -> anyhow::Result<AudioInfo> {
    let sample_rate = params.sample_rate.context("container declares no sample rate")?;
    let codec = if params.codec == CODEC_TYPE_OPUS {
        "opus".to_string()
    } else {
        symphonia::default::get_codecs()
            .get_codec(params.codec)
            .map_or_else(|| "unknown".to_string(), |d| d.short_name.to_string())
    };
    Ok(AudioInfo {
        sample_rate,
        channels: params.channels.map_or(0, |c| c.count()),
        n_frames: params.n_frames,
        codec,
        skipped_packets: 0,
        cut_short: false,
        jumped: false,
        trimmed_samples: 0,
    })
}

/// Read the container header only.
pub fn probe(path: &Path) -> anyhow::Result<AudioInfo> {
    let (_, _, params) = open(path)?;
    info_of(&params)
}

/// Decode and decimate on the fly so that `[0, f_max]` stays alias-free. Peak RAM is the decimated signal.
/// `Audio::sample_rate` is the decimated rate; `AudioInfo::sample_rate` is the container's.
pub fn decode_band(path: &Path, f_max: f64) -> anyhow::Result<(Audio, AudioInfo)> {
    decode_inner(path, Some(f_max))
}

pub(super) fn decode_all(path: &Path, f_max: Option<f64>) -> anyhow::Result<Audio> {
    decode_inner(path, f_max).map(|(a, _)| a)
}

fn decode_inner(path: &Path, f_max: Option<f64>) -> anyhow::Result<(Audio, AudioInfo)> {
    let mut mix = Mix::default();
    let mixed = decode_mixed(path, f_max, &mut mix)?;
    match mix.cancelled() {
        Some(c) => decode_mixed(path, f_max, &mut Mix::only(c)),
        None => Ok(mixed),
    }
}

fn decode_mixed(path: &Path, f_max: Option<f64>, mix: &mut Mix) -> anyhow::Result<(Audio, AudioInfo)> {
    let (mut reader, tid, params) = open(path)?;
    let mut info = info_of(&params)?;
    let sr = info.sample_rate;
    ensure!(sr > 0, "the file gives no sample rate");
    let mut decoder = guarded(|| PacketDecoder::new(&params, sr))?;
    info.trimmed_samples = leading_trim(path, reader.as_mut(), &params, sr);
    let mut skip = info.trimmed_samples as usize;
    let q = f_max.map_or(1, |f| decimation_factor(sr, f));
    let mut dec = (q > 1).then(|| Decimator::new(sr, q, f_max.unwrap_or(0.0)));
    let cap = params.n_frames.map_or(0, |n| (n / q as u64).min(1 << 28) as usize);
    let mut out = Vec::with_capacity(cap);
    let mut mono = Vec::new();
    let mut damage = Damage::default();
    let mut gaps = Gaps::default();
    // The container's unit of time in samples.
    let unit = params.time_base.map(|b| f64::from(b.numer) / f64::from(b.denom) * f64::from(sr));
    let mut n_read = 0usize;
    loop {
        // The readers stop with a panic on some files that were cut short. What came before is good.
        let packet = match guarded(|| Ok(reader.next_packet())) {
            Ok(Ok(p)) => p,
            Ok(Err(Error::IoError(e))) if e.kind() == ErrorKind::UnexpectedEof => break,
            Ok(Err(Error::ResetRequired)) => {
                info.cut_short = true;
                break;
            }
            Ok(Err(Error::IoError(e))) => return Err(e.into()),
            Ok(Err(e)) => {
                if damage.lost(e.into()) {
                    continue;
                }
                info.cut_short = true;
                break;
            }
            Err(e) => {
                damage.lost(e);
                info.cut_short = true;
                break;
            }
        };
        if packet.track_id() != tid {
            continue;
        }
        mono.clear();
        let missing = unit.map_or(0, |u| gaps.missing(packet.ts(), packet.dur(), u));
        match guarded(|| decoder.decode_mono(&packet, sr, mix, &mut mono)) {
            Ok(Decoded::Ok) => {
                damage.passed();
                gaps.heard(packet.dur(), &mut mono);
            }
            bad => {
                let why = match bad {
                    Ok(Decoded::Skipped(e)) | Err(e) => e,
                    Ok(Decoded::Ok) => unreachable!(),
                };
                info.skipped_packets += 1;
                if !damage.lost(why) {
                    info.cut_short = true;
                    break;
                }
                // As much silence, or every pass after it would seem to come too early.
                mono.clear();
                gaps.lost(packet.dur(), &mut mono);
            }
        }
        gaps.gave(mono.len());
        mono.splice(0..0, std::iter::repeat_n(0.0, missing));
        // A damaged file of plain numbers can hold some that are no sound. One would drown all the rest.
        mono.iter_mut().filter(|v| v.is_nan() || v.abs() > LOUDEST).for_each(|v| *v = 0.0);
        n_read += mono.len();
        let drop = skip.min(mono.len());
        skip -= drop;
        match dec.as_mut() {
            Some(d) => d.push(&mono[drop..], &mut out),
            None => out.extend_from_slice(&mono[drop..]),
        }
    }
    damage.judge()?;
    info.jumped = gaps.jumped;
    // Some readers take damage for the end of the file.
    let told = params.n_frames.zip(unit).map_or(0.0, |(n, u)| n as f64 * u);
    info.cut_short |= (n_read as f64) < 0.95 * told;
    if let Some(d) = dec {
        d.finish(&mut out);
    }
    if out.is_empty() {
        bail!("no audio decoded from {}", path.display());
    }
    Ok((
        Audio {
            sample_rate: sr / q,
            samples: out,
        },
        info,
    ))
}

/// Beyond any sample: also files of whole numbers written as floats stay far below.
pub(super) const LOUDEST: f32 = 1e7;

/// Most damaged packets in a row that are read past: some two seconds of AAC.
const MOST_LOST: usize = 100;

/// How much silence stands in for a damaged packet. The container says how long each packet lasts, but not always in samples,
/// so packets that could be decoded are the measure.
struct Gaps {
    /// Length in the container's units and in samples of the last packet with sound.
    known: Option<(u64, usize)>,
    /// Lengths of the damaged packets before the first good one.
    waiting: Vec<u64>,
    /// Time and length of the last packet in the container's units, and its samples.
    last: Option<(u64, u64, usize)>,
    /// The one before, in case that one gives no sound.
    before: Option<(u64, u64, usize)>,
    /// Silence put in since the last packet with sound.
    filled: usize,
    /// The times jump further than silence is put in for.
    jumped: bool,
    /// Shortest time from one packet to the next.
    step: u64,
}

impl Default for Gaps {
    fn default() -> Self {
        Gaps { known: None, waiting: Vec::new(), last: None, before: None, filled: 0, jumped: false, step: u64::MAX }
    }
}

impl Gaps {
    /// No packet is this many times as long as another in the same recording. More is damage too.
    const MOST: u64 = 64;
    /// Most packets missing in one place, some ten minutes. More says that the time is damaged.
    const LONGEST: f64 = 30_000.0;

    fn samples((of, n): (u64, usize), dur: u64) -> usize {
        if of == 0 || dur == 0 || dur / of > Self::MOST { n } else { (n as u64 * dur / of) as usize }
    }

    /// Samples of silence for a hole before the packet at `ts`: what the reader passed over as damaged, or a recorder left out.
    /// `unit` is the length of the container's unit in samples, `dur` what the container says of the packet's own length.
    fn missing(&mut self, ts: u64, dur: u64, unit: f64) -> usize {
        self.before = self.last.filter(|l| l.2 > 0);
        let Some((at, lasted, n)) = self.last.replace((ts, dur, 0)) else { return 0 };
        let step = ts.saturating_sub(at);
        self.step = self.step.min(step.max(1));
        // Longer than its sound alone isn't enough: some files give a wrong rate, and then every packet is.
        let hole = step as f64 * unit - (n + self.filled) as f64;
        // When its length and its sound agree the rate is right, and a hole is one even before any packet has followed closely.
        let sure = n > 0 && (0.75..1.34).contains(&(lasted as f64 * unit / n as f64));
        let real = n > 0 && (sure || step as f64 > 1.5 * self.step as f64) && hole > 0.5 * n as f64;
        if real && hole > Self::LONGEST * n as f64 {
            self.jumped = true;
            return 0;
        }
        let hole = if real { hole as usize } else { 0 };
        self.filled += hole;
        hole
    }

    /// The packet last asked about gave this many samples, silence included.
    fn gave(&mut self, n: usize) {
        if let Some(l) = &mut self.last {
            l.2 = n;
        }
        // Its time then counts as part of the hole before the next.
        if n == 0 && self.before.is_some() {
            self.last = self.before;
        } else {
            self.filled = 0;
        }
    }

    fn lost(&mut self, dur: u64, mono: &mut Vec<f32>) {
        match self.known {
            Some(k) => mono.resize(Self::samples(k, dur), 0.0),
            None => self.waiting.push(dur),
        }
    }

    fn heard(&mut self, dur: u64, mono: &mut Vec<f32>) {
        // The first packet of Vorbis gives no sound.
        if mono.is_empty() {
            return;
        }
        let k = (dur, mono.len());
        self.known = Some(k);
        let before = self.waiting.drain(..).map(|d| Self::samples(k, d)).sum();
        mono.splice(0..0, std::iter::repeat_n(0.0, before));
    }
}

/// How much of a recording could be decoded.
#[derive(Default)]
struct Damage {
    good: usize,
    bad: usize,
    in_a_row: usize,
    first: Option<anyhow::Error>,
}

impl Damage {
    fn passed(&mut self) {
        self.good += 1;
        self.in_a_row = 0;
    }

    /// Notes a packet that can't be used; whether to go on.
    fn lost(&mut self, why: anyhow::Error) -> bool {
        self.bad += 1;
        self.in_a_row += 1;
        self.first.get_or_insert(why);
        self.in_a_row <= MOST_LOST
    }

    /// Fails when less was good than bad: that is no recording with a flaw, but one that isn't understood.
    fn judge(self) -> anyhow::Result<()> {
        match self.first {
            Some(e) if self.good < self.bad => Err(e.context("this recording is too damaged to use, or of a kind that isn't supported")),
            _ => Ok(()),
        }
    }
}

/// `f`, with a panic turned into an error. The decoders are other people's code and files come damaged in every way.
fn guarded<T>(f: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(anyhow::anyhow!("the sound in this file is damaged")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_lasts_as_long_as_the_packet_it_stands_for() {
        let (mut g, mut v) = (Gaps::default(), Vec::new());
        g.lost(20, &mut v);
        g.lost(0, &mut v);
        assert!(v.is_empty());
        v = vec![1.0; 960];
        g.heard(20, &mut v);
        assert_eq!((v.len(), v[1919], v[1920]), (3 * 960, 0.0, 1.0));
        for (dur, n) in [(60, 2880), (10, 480), (0, 960), (u64::MAX, 960)] {
            v.clear();
            g.lost(dur, &mut v);
            assert_eq!(v.len(), n);
        }
    }

    #[test]
    fn a_hole_in_the_times_of_a_container_becomes_silence_too() {
        let mut g = Gaps::default();
        // 20 ms packets at 48 kHz, in ms.
        let mut at = |ts, n| {
            let hole = g.missing(ts, 0, 48.0);
            g.gave(n);
            hole
        };
        assert_eq!([at(0, 960), at(20, 960), at(41, 960), at(100, 960)], [0, 0, 0, 39 * 48]);
        assert_eq!([at(120, 2880), at(180, 960), at(u64::MAX, 960)], [0, 0, 0], "longer packets, and no such time");
        // A rate given twice too high isn't a hole behind every packet.
        let mut g = Gaps::default();
        for i in 0..5 {
            assert_eq!(g.missing(20 * i, 20, 96.0), 0);
            g.gave(960);
        }
        assert!(!g.jumped);
        // BUG-20261228-60: a packet without sound, and a jump too long to fill.
        let mut g = Gaps::default();
        for (ts, n, hole) in [(0, 960, 0), (20, 960, 0), (40, 0, 0), (60, 960, 960), (80, 960, 0), (180, 0, 80 * 48), (200, 960, 960), (220, 960, 0)] {
            assert_eq!(g.missing(ts, 20, 48.0), hole, "{ts}");
            g.gave(n);
        }
        assert_eq!((g.missing(3_600_000, 20, 48.0), g.jumped), (0, true));
        // BUG-20261228-52: holes from the first packet on, which no shorter step shows.
        let mut g = Gaps::default();
        for (ts, hole) in [(0, 0), (100, 80 * 48), (200, 80 * 48), (220, 0)] {
            assert_eq!(g.missing(ts, 20, 48.0), hole, "{ts}");
            g.gave(960);
        }
    }

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    /// Three bytes after the last box once made a whole phone recording unreadable.
    #[test]
    fn stray_bytes_and_leading_padding_are_kept_from_the_reader() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.m4a");
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            let mut src = boxes_only(File::open(&path).unwrap()).unwrap();
            let mut all = Vec::new();
            src.read_to_end(&mut all).unwrap();
            let len = all.len() as u64;
            assert_eq!(src.byte_len(), Some(len));
            // It can be read from anywhere, and seeks as any file does.
            for at in 0..len {
                let mut b = [0];
                assert_eq!(src.seek(SeekFrom::End(at as i64 - len as i64)).unwrap(), at);
                src.read_exact(&mut b).unwrap();
                assert_eq!(b[0], all[at as usize]);
                assert_eq!(src.seek(SeekFrom::Current(-1)).unwrap(), at);
            }
            assert!(src.seek(SeekFrom::End(-1 - len as i64)).is_err());
            assert_eq!(src.seek(SeekFrom::End(2)).unwrap(), len + 2);
            assert_eq!(src.read(&mut [0; 4]).unwrap(), 0);
            all
        };
        let ftyp = boxed(b"ftyp", &[1; 12]);
        let rest = [boxed(b"mdat", &[2; 100]), boxed(b"moov", &[3; 40])].concat();
        let whole = [&ftyp[..], &rest].concat();
        // A last box of 8 to 15 bytes, and padding ahead of the first.
        for n in [0, 4, 7] {
            let short = [&whole[..], &boxed(b"free", &vec![4; n])].concat();
            let padding = [boxed(b"free", &vec![5; n]), boxed(b"wide", &[])].concat();
            let padded = [&padding[..], &whole].concat();
            let turned = [&ftyp[..], &padding, &rest].concat();
            for (file, seen) in [(&whole, &whole), (&short, &short), (&padded, &turned)] {
                for stray in 0..8 {
                    assert_eq!(&read(&[&file[..], &vec![9; stray]].concat()), seen, "{n} {stray}");
                }
            }
        }
        // Not for this to judge: a long size that is less than its own head, a box cut short, and other kinds of file.
        let long = [&whole[..], &[0, 0, 0, 1], b"free", &[0, 0, 0, 0, 0, 0, 0, 9], &[7; 4]].concat();
        for same in [&long[..], &whole[..whole.len() - 4], &[7; 203], &boxed(b"free", &[0; 30])] {
            assert_eq!(read(same), same);
        }
    }
}
