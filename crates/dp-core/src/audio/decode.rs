use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, bail};
use symphonia::core::codecs::{CODEC_TYPE_NULL, CODEC_TYPE_OPUS, CodecParameters};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use super::Audio;
use super::packet::{Decoded, PacketDecoder};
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
    let (mut at, mut mp4) = (0, false);
    let (mut padding, mut ftyp) = (0, 0);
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
        at += size;
    }
    file.seek(SeekFrom::Start(0))?;
    let whole = if mp4 && len - at < BOX_HEAD { at } else { len };
    Ok(if whole < len || padding > 0 && ftyp > 0 { Box::new(Boxes { file, len: whole, at: 0, padding, ftyp }) } else { Box::new(file) })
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

fn open(path: &Path) -> anyhow::Result<(Box<dyn FormatReader>, u32, CodecParameters)> {
    let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mss = MediaSourceStream::new(boxes_only(file)?, Default::default());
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
        .with_context(|| format!("unrecognised container: {}", path.display()))?;
    let reader = probed.format;
    let track = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .context("no audio track")?;
    let (id, params) = (track.id, track.codec_params.clone());
    Ok((reader, id, params))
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
    let (mut reader, tid, params) = open(path)?;
    let mut info = info_of(&params)?;
    let sr = info.sample_rate;
    let mut decoder = PacketDecoder::new(&params, sr)?;
    info.trimmed_samples = leading_trim(path, reader.as_mut(), &params, sr);
    let mut skip = info.trimmed_samples as usize;
    let q = f_max.map_or(1, |f| decimation_factor(sr, f));
    let mut dec = (q > 1).then(|| Decimator::new(sr, q, f_max.unwrap_or(0.0)));
    let cap = params.n_frames.map_or(0, |n| (n / q as u64).min(1 << 28) as usize);
    let mut out = Vec::with_capacity(cap);
    let mut mono = Vec::new();
    loop {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != tid {
            continue;
        }
        mono.clear();
        if let Decoded::Skipped = decoder.decode_mono(&packet, sr, &mut mono)? {
            info.skipped_packets += 1;
            continue;
        }
        let drop = skip.min(mono.len());
        skip -= drop;
        match dec.as_mut() {
            Some(d) => d.push(&mono[drop..], &mut out),
            None => out.extend_from_slice(&mono[drop..]),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
