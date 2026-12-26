//! Packet → mono samples. symphonia for every codec it has; the pure-Rust `opus-decoder` for Opus, which
//! symphonia 0.5 lacks (YouTube itag 251 audio is Opus in WebM).

use anyhow::Context;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_OPUS, CodecParameters, Decoder, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::Packet;

pub(super) enum PacketDecoder {
    Symphonia { dec: Box<dyn Decoder>, buf: Option<SampleBuffer<f32>> },
    Opus { dec: Box<opus_decoder::OpusDecoder>, channels: usize, pcm: Vec<f32> },
}

/// Outcome of one packet: samples were appended, or the packet was corrupt and skipped.
pub(super) enum Decoded {
    Ok,
    Skipped(anyhow::Error),
}

impl PacketDecoder {
    pub fn new(params: &CodecParameters, sr: u32) -> anyhow::Result<Self> {
        if params.codec == CODEC_TYPE_OPUS {
            let channels = params
                .extra_data
                .as_deref()
                .filter(|h| h.len() >= 10 && &h[..8] == b"OpusHead")
                .map(|h| h[9] as usize)
                .or(params.channels.map(|c| c.count()))
                .or(params.channel_layout.map(|l| l.into_channels().count()))
                .unwrap_or(1);
            let dec = opus_decoder::OpusDecoder::new(sr, channels)
                .map_err(|e| anyhow::anyhow!("opus decoder: {e}"))
                .context("Opus streams with more than 2 channels or non-Opus rates are not supported")?;
            let pcm = vec![0.0; opus_decoder::OpusDecoder::MAX_FRAME_SIZE_48K * channels];
            return Ok(Self::Opus { dec: Box::new(dec), channels, pcm });
        }
        let dec = symphonia::default::get_codecs().make(params, &DecoderOptions::default())?;
        Ok(Self::Symphonia { dec, buf: None })
    }

    /// Decode one packet and append what `mix` makes of its channels to `mono`.
    pub fn decode_mono(&mut self, packet: &Packet, sr: u32, mix: &mut Mix, mono: &mut Vec<f32>) -> anyhow::Result<Decoded> {
        match self {
            Self::Opus { dec, channels, pcm } => {
                let n = match dec.decode_float(&packet.data, pcm, false) {
                    Ok(n) => n,
                    Err(e) => return Ok(Decoded::Skipped(anyhow::anyhow!("opus: {e}"))),
                };
                mix.add(&pcm[..n * *channels], *channels, mono);
            }
            Self::Symphonia { dec, buf } => {
                let b = match dec.decode(packet) {
                    Ok(b) => b,
                    // A damaged packet can also look like a feature nobody uses.
                    Err(e @ (Error::DecodeError(_) | Error::IoError(_) | Error::Unsupported(_) | Error::LimitError(_))) => return Ok(Decoded::Skipped(e.into())),
                    Err(e) => return Err(e.into()),
                };
                let spec = *b.spec();
                anyhow::ensure!(spec.rate == sr, "sample rate changes mid-stream ({sr} -> {})", spec.rate);
                let n_ch = spec.channels.count().max(1);
                if buf.as_ref().is_none_or(|s| s.capacity() < b.capacity() * n_ch) {
                    *buf = Some(SampleBuffer::new(b.capacity() as u64, spec));
                }
                let sb = buf.as_mut().expect("allocated above");
                sb.copy_interleaved_ref(b);
                mix.add(sb.samples(), n_ch, mono);
            }
        }
        Ok(Decoded::Ok)
    }
}

/// From several channels to one: their mean, or one of them alone.
#[derive(Default)]
pub struct Mix {
    only: Option<usize>,
    /// Energy of each channel, and of their mean.
    each: Vec<f64>,
    mean: f64,
}

/// A mean with less than this share of the loudest channel's energy (-20 dB) has lost the sound.
const CANCELLED: f64 = 0.01;

impl Mix {
    pub fn only(channel: usize) -> Mix {
        Mix { only: Some(channel), ..Mix::default() }
    }

    fn add(&mut self, interleaved: &[f32], n_ch: usize, mono: &mut Vec<f32>) {
        if let Some(c) = self.only {
            mono.extend(interleaved.chunks_exact(n_ch).map(|fr| fr[c.min(n_ch - 1)]));
            return;
        }
        let scale = 1.0 / n_ch as f32;
        let from = mono.len();
        mono.extend(interleaved.chunks_exact(n_ch).map(|fr| fr.iter().sum::<f32>() * scale));
        if n_ch > 1 {
            // Numbers that are no sound are left out here as they are later.
            let energy = |v: &f32| if v.abs() <= super::decode::LOUDEST { f64::from(*v).powi(2) } else { 0.0 };
            self.each.resize(self.each.len().max(n_ch), 0.0);
            self.mean += mono[from..].iter().map(energy).sum::<f64>();
            for fr in interleaved.chunks_exact(n_ch) {
                self.each.iter_mut().zip(fr).for_each(|(e, v)| *e += energy(v));
            }
        }
    }

    /// The loudest channel, if the channels cancel each other out, as when one of two was wired the wrong way round.
    pub fn cancelled(&self) -> Option<usize> {
        let (c, most) = self.each.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        (self.only.is_none() && self.mean < CANCELLED * most).then_some(c)
    }
}
