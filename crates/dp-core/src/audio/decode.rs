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

/// An MP4 or M4A without what follows its last whole box: the reader takes a few stray bytes there for a box and refuses the
/// file. Anything else as it is.
fn boxes_only(mut file: File) -> std::io::Result<Box<dyn MediaSource>> {
    let len = file.metadata()?.len();
    let (mut at, mut head) = (0, [0; 16]);
    // A box that is cut short is left for the reader to judge.
    while len - at >= 16 {
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head)?;
        if at == 0 && &head[4..8] != b"ftyp" {
            break;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => len - at,
            1 => u64::from_be_bytes([head[8], head[9], head[10], head[11], head[12], head[13], head[14], head[15]]),
            n => u64::from(n),
        };
        if size < BOX_HEAD || size > len - at {
            break;
        }
        at += size;
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(if at > 0 && len - at < BOX_HEAD { Box::new(Cut { file, len: at, at: 0 }) } else { Box::new(file) })
}

/// The first `len` bytes of a file.
struct Cut {
    file: File,
    len: u64,
    at: u64,
}

impl Read for Cut {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (&mut self.file).take(self.len.saturating_sub(self.at)).read(buf)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Cut {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let to = match to {
            SeekFrom::End(d) => SeekFrom::Start(self.len.saturating_add_signed(d)),
            other => other,
        };
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

impl MediaSource for Cut {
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

    /// Three bytes after the last box once made a whole phone recording unreadable.
    #[test]
    fn stray_bytes_after_the_last_box_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let boxed = |kind: &[u8; 4], n: u32| [&(n + 8).to_be_bytes()[..], kind, &vec![7; n as usize]].concat();
        let whole = [boxed(b"ftyp", 12), boxed(b"mdat", 100), boxed(b"moov", 40)].concat();
        let len = |bytes: &[u8]| {
            let path = dir.path().join("a.m4a");
            std::fs::write(&path, bytes).unwrap();
            let mut src = boxes_only(File::open(&path).unwrap()).unwrap();
            let mut all = Vec::new();
            src.read_to_end(&mut all).unwrap();
            assert!(bytes.starts_with(&all) && src.byte_len() == Some(all.len() as u64));
            assert_eq!(src.seek(SeekFrom::End(-40)).unwrap(), all.len() as u64 - 40);
            all.len()
        };
        assert_eq!(len(&whole), whole.len());
        assert_eq!(len(&[&whole[..], b"0))"].concat()), whole.len());
        // Not for this to judge: a box cut short, and other kinds of file.
        assert_eq!(len(&whole[..whole.len() - 4]), whole.len() - 4);
        assert_eq!(len(&[7; 203]), 203);
    }
}
