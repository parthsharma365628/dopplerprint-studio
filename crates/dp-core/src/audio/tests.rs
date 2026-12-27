use std::path::{Path, PathBuf};

use super::resample::{decimate_for, decimation_factor};
use super::*;

fn tone(sr: u32, secs: f64, f: f64, amp: f32) -> Vec<f32> {
    (0..(sr as f64 * secs) as usize)
        .map(|i| amp * (2.0 * std::f64::consts::PI * f * i as f64 / sr as f64).sin() as f32)
        .collect()
}

fn noise(n: usize, sigma: f32, mut seed: u64) -> Vec<f32> {
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..n)
        .map(|_| sigma * ((-2.0 * next().max(1e-300).ln()).sqrt() * (2.0 * std::f64::consts::PI * next()).cos()) as f32)
        .collect()
}

fn tmp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dp_audio_{}_{name}", std::process::id()))
}

fn write_wav16(path: &Path, sr: u32, channels: u16, interleaved: &[f32]) {
    let data: Vec<u8> = interleaved
        .iter()
        .flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&channels.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * channels as u32 * 2).to_le_bytes());
    b.extend_from_slice(&(channels * 2).to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&data);
    std::fs::write(path, b).unwrap();
}

fn peak_freq(spec: &LogSpectrogram) -> f64 {
    let mid = spec.n_t / 2;
    let row = spec.row(mid);
    let b = (0..spec.n_f).max_by(|&a, &b| row[a].total_cmp(&row[b])).unwrap();
    spec.freq_of(b as f64)
}

#[test]
fn decode_wav_stereo_downmix_and_rate() {
    let sr = 22050;
    let left = tone(sr, 2.0, 300.0, 0.5);
    let inter: Vec<f32> = left.iter().flat_map(|&x| [x, 0.6 * x]).collect();
    let left: Vec<f32> = left.iter().map(|x| 0.8 * x).collect();
    let p = tmp_path("stereo.wav");
    write_wav16(&p, sr, 2, &inter);
    let a = decode(&p).unwrap();
    let info = probe(&p).unwrap();
    std::fs::remove_file(&p).ok();
    assert_eq!(a.sample_rate, 22050);
    assert_eq!(info.sample_rate, 22050);
    assert_eq!(info.channels, 2);
    assert_eq!(a.samples.len(), left.len());
    let err = a
        .samples
        .iter()
        .zip(&left)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(err < 1e-3, "downmix error {err}");
}

/// One channel wired the wrong way round, a dead one beside it or not.
#[test]
fn channels_that_cancel_out_leave_the_louder_one() {
    let p = tmp_path("wrong_way.wav");
    let (l, sr) = (tone(8000, 2.0, 250.0, 0.4), 8000);
    let made = |right: &dyn Fn(f32) -> f32| {
        write_wav16(&p, sr, 2, &l.iter().flat_map(|&v| [v, right(v)]).collect::<Vec<_>>());
        let a = decode(&p).unwrap();
        (a.samples.len(), a.samples.iter().fold(0f32, |m, v| m.max(v.abs())))
    };
    for (right, loud) in [(&(|v: f32| -v) as &dyn Fn(f32) -> f32, 0.4), (&|v| -0.95 * v, 0.4), (&|_| 0.0, 0.2), (&|v| v, 0.4)] {
        let (n, most) = made(right);
        assert!(n == l.len() && (most - loud).abs() < 0.001, "{most} against {loud}");
    }
}

#[test]
fn decode_mp3_fixture() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/audio/testdata/tone250.mp3");
    let a = decode(&p).unwrap();
    assert_eq!(a.sample_rate, 16000);
    assert!((a.duration_s() - 4.0).abs() < 0.1, "duration {}", a.duration_s());
    let (band, info) = decode_band(&p, 1000.0).unwrap();
    assert_eq!(info.sample_rate, 16000);
    assert_eq!(band.sample_rate, 16000 / decimation_factor(16000, 1000.0));
    let spec = log_power_spectrogram(
        &band,
        &SpecParams {
            win_s: 0.5,
            hop_s: 0.125,
            ..Default::default()
        },
    );
    assert!((peak_freq(&spec) / 250.0 - 1.0).abs() < 0.006);
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/audio/testdata").join(name)).unwrap()
}

/// `bytes` read as a file called `name`.
fn decode_bytes(name: &str, bytes: &[u8]) -> anyhow::Result<(Audio, AudioInfo)> {
    let p = tmp_path(name);
    std::fs::write(&p, bytes).unwrap();
    let r = decode_band(&p, 1000.0);
    std::fs::remove_file(&p).ok();
    r
}

/// Four seconds of 250 Hz, however they are packed.
#[test]
fn every_kind_of_recording_keeps_its_length_and_pitch() {
    for name in ["tone250.aac", "tone250.webm", "tone250-opus.mp4", "tone250-alac.m4a", "tone250-pieces.m4a", "tone250-video.mov"] {
        let (a, _) = decode_bytes(name, &fixture(name)).unwrap();
        assert!((a.duration_s() - 4.0).abs() < 0.1, "{name}: {} s", a.duration_s());
        let spec = log_power_spectrogram(&a, &SpecParams { win_s: 0.5, hop_s: 0.125, ..Default::default() });
        assert!((peak_freq(&spec) / 250.0 - 1.0).abs() < 0.006, "{name}");
    }
}

/// A recorder that crashed or ran out of power leaves a file without its end.
#[test]
fn a_recording_without_its_end_gives_what_is_there() {
    for name in ["tone250.aac", "tone250.webm", "tone250-pieces.m4a", "tone250.mp3"] {
        let all = fixture(name);
        let (a, _) = decode_bytes(&format!("cut-{name}"), &all[..all.len() * 7 / 10]).unwrap();
        assert!((1.5..3.5).contains(&a.duration_s()), "{name}: {} s", a.duration_s());
    }
    let all = fixture("tone250-alac.m4a");
    let e = decode_bytes("cut.m4a", &all[..all.len() / 2]).unwrap_err();
    assert!(e.to_string().contains("cut short"), "{e:#}");
    let e = decode_bytes("page.m4a", b"<html><body>Sign in</body></html>").unwrap_err();
    assert!(e.to_string().contains("can't be read as sound"), "{e:#}");
}

/// Damaged spots once cost the whole recording. Later sound must also stay at its time.
#[test]
fn damaged_spots_become_silence_of_the_same_length() {
    let mut b = fixture("tone250.aac");
    let whole = decode_bytes("whole.aac", &b).unwrap().0.duration_s();
    // Scrambles the sound of two frames, behind their headers.
    let frames: Vec<usize> = std::iter::successors(Some(0), |&i| {
        let n = (usize::from(b.get(i + 3)? & 3) << 11) | (usize::from(b[i + 4]) << 3) | usize::from(b[i + 5] >> 5);
        (i + n < b.len()).then_some(i + n)
    })
    .collect();
    for &i in &frames[20..22] {
        b[i + 7..i + 20].fill(0xB7);
    }
    let (a, info) = decode_bytes("spots.aac", &b).unwrap();
    assert!(info.skipped_packets > 0, "nothing was damaged, so this shows nothing");
    assert!((a.duration_s() - whole).abs() < 0.01, "{} s of {whole}", a.duration_s());
    // From the first one on, when there is no good one yet to go by.
    let mut b = fixture("tone250.aac");
    for &i in &frames[..3] {
        b[i + 7..i + 20].fill(0xB7);
    }
    let (a, info) = decode_bytes("start.aac", &b).unwrap();
    assert!(info.skipped_packets > 0);
    assert!((a.duration_s() - whole).abs() < 0.01, "{} s of {whole}", a.duration_s());
    // Damaged throughout.
    for &i in &frames {
        b[i + 7..(i + 20).min(fixture("tone250.aac").len())].fill(0xB7);
    }
    let e = decode_bytes("ruin.aac", &b).unwrap_err();
    assert!(e.to_string().contains("too damaged"), "{e:#}");
}

/// BUG-20261228-43: the reader itself passes over what it can't make out. The sound behind it must stay at its time, and
/// sound that is lost with it has to be told.
#[test]
fn a_hole_in_a_container_with_times_keeps_what_follows_in_place() {
    let (all, info) = decode_bytes("whole.webm", &fixture("tone250.webm")).unwrap();
    assert!(!info.cut_short);
    let n = fixture("tone250.webm").len();
    let (mut kept, mut cut) = (0, 0);
    for at in (n / 4..n * 3 / 4).step_by(n / 40) {
        let mut b = fixture("tone250.webm");
        b[at..at + 600].fill(0xFF);
        let (a, info) = decode_bytes(&format!("hole{at}.webm"), &b).unwrap();
        eprintln!("{at}: {:.2} s, {} skipped, cut short: {}", a.duration_s(), info.skipped_packets, info.cut_short);
        let whole = (a.duration_s() - all.duration_s()).abs() < 0.05;
        assert!(whole != info.cut_short, "{at}: {} s of {}", a.duration_s(), all.duration_s());
        if whole { kept += 1 } else { cut += 1 }
    }
    assert!(kept > 0 && cut > 0, "{kept} {cut}");
}

/// Float samples as a crash leaves them, in a file that is marked as one that may pass 4 GB.
#[test]
fn numbers_that_are_no_sound_are_left_out() {
    let mut v = tone(8000, 2.0, 250.0, 0.5);
    (v[100], v[200], v[300]) = (f32::NAN, f32::INFINITY, 3e38);
    let data: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut b = [&b"RF64\xFF\xFF\xFF\xFFWAVEds64"[..], &28u32.to_le_bytes(), &[0; 28], b"fmt ", &16u32.to_le_bytes(), &[3, 0, 1, 0]].concat();
    for n in [8000u32, 32000, 32 << 16 | 4] {
        b.extend(n.to_le_bytes());
    }
    b.extend(b"data\xFF\xFF\xFF\xFF");
    b.extend(data);
    let (a, _) = decode_bytes("float.wav", &b).unwrap();
    assert!((a.duration_s() - 2.0).abs() < 0.01, "{}", a.duration_s());
    assert!(a.samples.iter().all(|x| x.abs() < 0.8));
}

#[test]
fn decimation_is_exact_rate_and_rejects_aliases() {
    assert_eq!(decimation_factor(48000, 1000.0), 16);
    assert_eq!(decimation_factor(44100, 1000.0), 15);
    assert_eq!(decimation_factor(8000, 1000.0), 2);
    let sr = 48000;
    let pass = Audio {
        sample_rate: sr,
        samples: tone(sr, 4.0, 300.0, 0.5),
    };
    let alias = Audio {
        sample_rate: sr,
        samples: tone(sr, 4.0, 2500.0, 0.5),
    };
    let rms = |a: &Audio| {
        let d = decimate_for(a, 1000.0);
        assert_eq!(d.sample_rate, 3000);
        let s = &d.samples[3000..9000];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    };
    let (rp, ra) = (rms(&pass), rms(&alias));
    assert!((rp / (0.5 / 2f32.sqrt()) - 1.0).abs() < 0.01, "passband rms {rp}");
    assert!(ra / rp < 1e-3, "alias leak {}", ra / rp);
}

#[test]
fn log_axis_peak_and_low_frequency_interpolation() {
    let sr = 4000;
    for f in [23.0, 61.0, 140.0, 777.0] {
        let mut s = tone(sr, 20.0, f, 0.3);
        let n = noise(s.len(), 0.05, 7);
        s.iter_mut().zip(n).for_each(|(x, n)| *x += n);
        let spec = log_power_spectrogram(
            &Audio {
                sample_rate: sr,
                samples: s,
            },
            &SpecParams::default(),
        );
        let pf = peak_freq(&spec);
        assert!((pf / f - 1.0).abs() < 0.008, "{f} Hz peaked at {pf}");
    }
}

#[test]
fn whitening_is_gain_invariant() {
    let sr = 4000;
    let mut s = tone(sr, 60.0, 120.0, 0.1);
    let n = noise(s.len(), 0.2, 3);
    s.iter_mut().zip(n).for_each(|(x, n)| *x += n);
    let loud: Vec<f32> = s.iter().map(|x| x * 1000.0).collect();
    let p = SpecParams::default();
    let w = WhitenParams {
        mains_hz: Some(60.0),
        ..Default::default()
    };
    let a = spectrogram::log_spectrogram_with(
        &Audio {
            sample_rate: sr,
            samples: s,
        },
        &p,
        &w,
    );
    let b = spectrogram::log_spectrogram_with(
        &Audio {
            sample_rate: sr,
            samples: loud,
        },
        &p,
        &w,
    );
    let diff = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(diff < 1e-3, "max |Δz| = {diff}");
    let notch = a.bin_of(120.0).round() as usize;
    assert_eq!(a.row(a.n_t / 2)[notch], 0.0, "120 Hz mains harmonic notched");
}

#[test]
fn whitened_noise_is_standardised() {
    let sr = 4000;
    let s = noise(sr as usize * 120, 0.1, 11);
    let spec = log_spectrogram(
        &Audio {
            sample_rate: sr,
            samples: s,
        },
        &SpecParams::default(),
    );
    let n = spec.data.len() as f64;
    let mean = spec.data.iter().map(|&x| x as f64).sum::<f64>() / n;
    let sd = (spec.data.iter().map(|&x| (x as f64 - mean).powi(2)).sum::<f64>() / n).sqrt();
    assert!(mean.abs() < 0.2 && (sd - 1.0).abs() < 0.25, "mean {mean} sd {sd}");
}

#[test]
fn multi_window_shares_grid() {
    let sr = 4000;
    let mut s: Vec<f32> = (0..sr as usize * 30)
        .map(|i| {
            let t = i as f64 / sr as f64;
            (0.01 * (2.0 * std::f64::consts::PI * (150.0 * t + 50.0 * t * t / 30.0)).sin()) as f32
        })
        .collect();
    let n = noise(s.len(), 0.05, 5);
    s.iter_mut().zip(n).for_each(|(x, n)| *x += n);
    let a = Audio {
        sample_rate: sr,
        samples: s,
    };
    let specs = log_spectrogram_multi(&a, &SpecParams::default(), &WhitenParams::default(), &[0.5, 1.0, 2.0]);
    assert!(specs.iter().all(|s| s.n_t == specs[0].n_t && s.n_f == specs[0].n_f));
    let c = combine_max(&specs).unwrap();
    assert!((peak_freq(&c) / 200.0 - 1.0).abs() < 0.008);
}

#[test]
fn parallel_decimation_equals_streaming() {
    use super::resample::Decimator;
    for (n, q) in [(1, 3), (50, 4), (99_999, 6), (300_001, 12)] {
        let x = noise(n, 0.3, n as u64);
        let mut d = Decimator::new(48_000, q, 1_500.0);
        let want = d.decimate_all(&x);
        let mut got = Vec::new();
        for chunk in x.chunks(7_919) {
            d.push(chunk, &mut got);
        }
        d.finish(&mut got);
        assert_eq!(got, want, "n {n} q {q}");
    }
}

#[test]
fn levelling_across_pitch_removes_noise_that_raises_only_some_pitches() {
    // Two octaves of a six-octave band swell together every few seconds; one bin among them holds a tone for a while.
    let (n_t, n_f, bpo, tone) = (400, 97, 16.0, 24);
    let freqs: Vec<f64> = (0..n_f).map(|b| 20.0 * (b as f64 / bpo).exp2()).collect();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut uniform = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f32 / (1u64 << 53) as f32
    };
    let power: Vec<f32> = (0..n_t * n_f)
        .map(|i| {
            let (t, b) = (i / n_f, i % n_f);
            let swell = if b < 32 && (t / 12) % 2 == 1 { 2.0 } else { 0.0 };
            let held = if b == tone && (150..250).contains(&t) { 2.0 } else { 0.0 };
            (swell + held + uniform()).exp()
        })
        .collect();
    let contrast = |local_octaves: f64| {
        let z = whiten::whiten(&power, n_t, n_f, 0.25, &freqs, &WhitenParams { local_octaves, ..Default::default() });
        let mean = |b: usize, t: std::ops::Range<usize>| t.clone().map(|t| z[t * n_f + b]).sum::<f32>() / t.len() as f32;
        // The tone over what the swells alone leave in a bin beside it.
        let swells = (0..n_t).filter(|t| (t / 12) % 2 == 1).map(|t| z[t * n_f + tone + 4].abs()).sum::<f32>() / 200.0;
        mean(tone, 150..250) / swells
    };
    let (off, on) = (contrast(0.0), contrast(0.5));
    assert!(on > 1.3 * off, "tone over swells: {off:.2} without levelling, {on:.2} with");
}
