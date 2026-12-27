use super::fit::cv_freq;
use super::testsynth::{Flyover, Rng};
use super::*;
use crate::audio::{Audio, SpecParams, log_spectrogram};

const C: f64 = 343.0;

fn within(x: f64, r: (f64, f64)) -> bool {
    r.0 <= x && x <= r.1
}

/// `truth` = (f0, v, d, t_cpa_arrive); the ridge spans [t0, t1] at 0.25 s.
pub(super) fn ridge_from_model(truth: (f64, f64, f64, f64), t0: f64, t1: f64, noise_hz: f64, seed: u64) -> Ridge {
    let (f0, v, d, ta) = truth;
    let mut rng = Rng(seed);
    let t: Vec<f64> = (0..).map(|k| t0 + 0.25 * k as f64).take_while(|&t| t <= t1).collect();
    let f_hz = t
        .iter()
        .map(|&t| cv_freq(f0, v, d, ta, C, t) + noise_hz * rng.gauss())
        .collect();
    let snr = vec![3.0; t.len()];
    Ridge { t, f_hz, snr }
}

#[test]
fn cv_formula_limits() {
    let (f0, v, d, ta) = (100.0, 60.0, 500.0, 50.0);
    assert!(
        (cv_freq(f0, v, d, ta, C, ta) - f0).abs() < 1e-9,
        "f = f0 when the CPA sound arrives"
    );
    assert!((cv_freq(f0, v, d, ta, C, -1e6) - f0 * C / (C - v)).abs() < 1e-3);
    assert!((cv_freq(f0, v, d, ta, C, 1e6) - f0 * C / (C + v)).abs() < 1e-3);
}

#[test]
fn fit_recovers_full_pass_with_outliers() {
    let (f0, v, d, ta) = (112.0, 70.0, 900.0, 60.0);
    let mut r = ridge_from_model((f0, v, d, ta), 0.0, 120.0, 0.15, 5);
    for i in (0..r.f_hz.len()).step_by(17) {
        r.f_hz[i] += 6.0;
    }
    let fit = fit_cv(&r, C);
    let b = &fit.best;
    assert!((b.f0 / f0 - 1.0).abs() < 0.003, "f0 {}", b.f0);
    assert!((b.v / v - 1.0).abs() < 0.03, "v {}", b.v);
    assert!((b.d_cpa / d - 1.0).abs() < 0.08, "d {}", b.d_cpa);
    assert!((b.t_cpa_arrive - ta).abs() < 0.5, "ta {}", b.t_cpa_arrive);
    assert!(fit.rmse_hz < 0.3, "rmse {}", fit.rmse_hz);
    assert!(
        within(v, fit.v_range) && within(d, fit.d_range) && within(f0, fit.f0_range) && within(ta, fit.t_cpa_range)
    );
    assert!(
        fit.v_range.0 <= v * 0.8 && fit.d_range.1 >= 2.0 * d * 0.99,
        "manoeuvre floors applied: {fit:?}"
    );
}

#[test]
fn fit_partial_receding_ridge_keeps_truth_in_bounds() {
    let (f0, v, d, ta) = (85.0, 50.0, 400.0, 20.0);
    let r = ridge_from_model((f0, v, d, ta), 14.0, 70.0, 0.1, 9);
    let fit = fit_cv(&r, C);
    assert!(
        within(v, fit.v_range) && within(d, fit.d_range) && within(f0, fit.f0_range),
        "{fit:?}"
    );
    assert!(within(v * v / d, fit.kappa_range.expect("kappa")), "{fit:?}");
}

#[test]
fn kappa_narrows_d_for_a_known_speed() {
    let (f0, v, d, ta) = (100.0, 60.0, 900.0, 30.0);
    let fit = fit_cv(&ridge_from_model((f0, v, d, ta), 0.0, 60.0, 0.1, 3), C);
    let k = fit.kappa_range.expect("kappa");
    assert!(within(v * v / d, k), "{fit:?}");
    let spec = crate::search::EventSpec {
        window: (0.0, 60.0),
        t_cpa_audio: ta,
        d_range: fit.d_range,
        v_range: fit.v_range,
        f0_range: fit.f0_range,
        t_cpa_halfwidth_s: 0.0,
        kappa_range: fit.kappa_range,
        tone: None,
    };
    let (lo, hi) = spec.d_range_at(v);
    assert!(lo <= d && d <= hi && hi / lo < fit.d_range.1 / fit.d_range.0, "{lo}..{hi} vs {:?}", fit.d_range);
    let (lo, hi) = spec.d_range_at(5.0 * v);
    assert!(lo > hi, "a 5× speed cannot produce this curve within d_range: {lo}..{hi}");
}

fn flyover(f0: f64, v: f64, d: f64, ta: f64, harmonics: Vec<(u32, f64)>) -> Flyover {
    Flyover {
        f0,
        v,
        d,
        ta,
        alt_frac: 0.7,
        mic_h: 4.0,
        reflect: 0.8,
        harmonics,
        c: C,
    }
}

fn discover_audio(samples: Vec<f32>, sr: u32) -> Vec<Event> {
    let spec = log_spectrogram(
        &Audio {
            sample_rate: sr,
            samples,
        },
        &SpecParams::default(),
    );
    discover(&spec)
}

#[test]
fn discovers_faint_flyover_with_missing_fundamental_and_fringes() {
    let sr = 4000;
    let (f0, v, d, ta) = (72.0, 55.0, 700.0, 80.0);
    let fly = flyover(f0, v, d, ta, vec![(2, 0.02), (3, 0.016), (4, 0.012), (5, 0.008)]);
    let audio = fly.render(sr, 170.0, 0.25, &mut Rng(42));
    let events = discover_audio(audio, sr);
    assert_eq!(
        events.len(),
        1,
        "{:#?}",
        events.iter().map(|e| (&e.harmonics, &e.fit)).collect::<Vec<_>>()
    );
    let e = &events[0];
    let h = e.ridge_harmonic as f64;
    let fund = e.fit.best.f0 / h;
    eprintln!(
        "harmonics {:?} ridge_h {} snr {:.1} fit {:?}",
        e.harmonics, h, e.snr, e.fit
    );
    assert!(!e.harmonics.contains(&1), "fundamental was never emitted");
    assert!(e.harmonics.len() >= 2);
    assert!((fund / f0 - 1.0).abs() < 0.01, "fundamental {fund}");
    assert!(within(h * f0, e.fit.f0_range), "f0 range {:?}", e.fit.f0_range);
    assert!(within(v, e.fit.v_range), "v range {:?}", e.fit.v_range);
    assert!(within(d, e.fit.d_range), "d range {:?}", e.fit.d_range);
    assert!(within(ta, e.fit.t_cpa_range), "t range {:?}", e.fit.t_cpa_range);
    assert!((e.fit.best.v / v - 1.0).abs() < 0.1, "v {}", e.fit.best.v);
}

#[test]
fn separates_two_overlapping_aircraft_and_finds_low_doppler_pass() {
    let sr = 4000;
    let a = flyover(95.0, 65.0, 600.0, 60.0, vec![(1, 0.03), (2, 0.02), (3, 0.01)]);
    let b = flyover(130.0, 70.0, 900.0, 75.0, vec![(1, 0.03), (2, 0.015)]);
    let slow = flyover(160.0, 12.0, 150.0, 150.0, vec![(1, 0.03), (2, 0.02)]);
    let mut rng = Rng(7);
    let mut s = a.render(sr, 190.0, 0.2, &mut rng);
    for other in [
        b.render(sr, 190.0, 0.0, &mut rng),
        slow.render(sr, 190.0, 0.0, &mut rng),
    ] {
        s.iter_mut().zip(other).for_each(|(x, y)| *x += y);
    }
    let events = discover_audio(s, sr);
    let summary: Vec<_> = events
        .iter()
        .map(|e| {
            (
                e.fit.best.t_cpa_arrive,
                e.fit.best.f0 / e.ridge_harmonic as f64,
                e.fit.best.v,
                e.snr,
            )
        })
        .collect();
    eprintln!("{summary:?}");
    for (f0, v, ta) in [(95.0, 65.0, 60.0), (130.0, 70.0, 75.0), (160.0, 12.0, 150.0)] {
        // Harmonic number is unknowable when only one line survives (here a Lloyd null sits on the slow
        // pass's fundamental at CPA), so accept integer multiples.
        let hit = events.iter().filter(|e| {
            let k = e.fit.best.f0 / e.ridge_harmonic as f64 / f0;
            (k - k.round()).abs() < 0.02 * k
                && (1.0..=3.0).contains(&k.round())
                && within(ta, e.fit.t_cpa_range)
                && within(v, e.fit.v_range)
        });
        assert_eq!(hit.count(), 1, "f0 {f0}: {summary:?}");
    }
    assert_eq!(events.len(), 3, "{summary:?}");
}

#[test]
fn pure_noise_yields_no_events() {
    let sr = 4000;
    let mut rng = Rng(99);
    let s: Vec<f32> = (0..sr as usize * 300).map(|_| (0.2 * rng.gauss()) as f32).collect();
    let events = discover_audio(s, sr);
    assert!(
        events.is_empty(),
        "{:?}",
        events.iter().map(|e| (e.snr, &e.fit)).collect::<Vec<_>>()
    );
}

#[test]
fn clipped_flat_top_reads_as_its_centre() {
    let row = [0.0, 1.0, 8.0, 8.0, 8.0, 2.0, 0.0, 0.0];
    assert_eq!(candidate::peak_near(&row, 2.0), Some((3.0, 8.0)));
    let row = [0.0, 1.0, 8.0, 8.0, 1.0, 0.0];
    assert_eq!(candidate::peak_near(&row, 3.0), Some((2.5, 8.0)));
}

/// A steady-noise flyover with its audio, spectrogram and the default settings.
fn heard_flyover() -> (Audio, crate::audio::LogSpectrogram, crate::events::DiscoverConfig) {
    let fly = flyover(90.0, 55.0, 600.0, 60.0, vec![(1, 0.03), (2, 0.02), (3, 0.012)]);
    let audio = Audio { sample_rate: 4000, samples: fly.render(4000, 120.0, 0.2, &mut Rng(7)) };
    let cfg = crate::events::DiscoverConfig::default();
    let spec = cfg.front.spectrogram(&audio);
    (audio, spec, cfg)
}

#[test]
fn trace_shows_its_working_and_finds_the_same_events() {
    let (audio, spec, cfg) = heard_flyover();
    let tr = crate::events::explain::trace(&audio, &spec, &cfg);
    let plain = crate::events::discover_refined(&audio, &spec, &cfg);
    assert_eq!(events_json(&tr.events), events_json(&plain));
    assert_eq!(plain.len(), 1);
    assert!(!tr.pieces.is_empty() && tr.stacked.data.len() == spec.data.len());

    let mut strict = cfg.clone();
    strict.params.min_duration_s = 500.0;
    let tr = crate::events::explain::trace(&audio, &spec, &strict);
    assert!(tr.events.is_empty());
    assert!(matches!(tr.dropped[0].1, crate::events::Dropped::TooShort(s) if s > 30.0), "{:?}", tr.dropped[0].1);
}

fn events_json(e: &[Event]) -> String {
    crate::events::events_to_json(e).unwrap()
}

#[test]
fn a_rough_drawn_curve_snaps_to_the_real_line() {
    use crate::events::explain::{DrawError, event_from_curve};
    let (audio, spec, cfg) = heard_flyover();
    // Second overtone, drawn 3% sharp with five points.
    let f = |t: f64| 1.03 * 2.0 * super::fit::cv_freq(90.0, 55.0, 600.0, 60.0, C, t);
    let pts: Vec<[f64; 2]> = [20.0, 45.0, 60.0, 75.0, 105.0].map(|t| [t, f(t)]).to_vec();
    let (e, objection) = event_from_curve(&audio, &spec, &cfg, &pts, true).unwrap();
    assert_eq!((e.ridge_harmonic, objection), (2, None), "{:?}", e.harmonics);
    let b = &e.fit.best;
    assert!((b.f0 / 180.0 - 1.0).abs() < 0.01 && (b.t_cpa_arrive - 60.0).abs() < 1.5, "{b:?}");
    assert!(within(600.0, e.fit.d_range) && within(55.0, e.fit.v_range), "{:?}", e.fit);

    let (raw, _) = event_from_curve(&audio, &spec, &cfg, &pts, false).unwrap();
    assert!((raw.ridge.f_hz[0] / f(raw.ridge.t[0]) - 1.0).abs() < 1e-3, "used as drawn");

    let err = |p: &[[f64; 2]]| event_from_curve(&audio, &spec, &cfg, p, true).unwrap_err();
    assert_eq!(err(&[]), DrawError::TooShort);
    assert_eq!(err(&[[10.0, 200.0], [11.0, 190.0]]), DrawError::TooShort);
    assert_eq!(err(&[[10.0, 200.0], [40.0, 5.0]]), DrawError::OutOfRange);
}

/// A tone that rises and falls, as an aircraft circling nearby sounds, with some noise.
fn swinging_tone(dur: f64, period_s: f64, depth: f64) -> Audio {
    let (sr, mut rng, mut phase) = (4000u32, Rng(11), 0.0_f64);
    let samples = (0..(dur * sr as f64) as usize)
        .map(|i| {
            let t = i as f64 / sr as f64;
            phase += std::f64::consts::TAU * 110.0 * (1.0 + depth * (std::f64::consts::TAU * t / period_s).sin()) / sr as f64;
            let tone: f64 = (1..=4).map(|h| (h as f64 * phase).sin() / h as f64).sum();
            (0.1 * tone + 0.05 * rng.gauss()) as f32
        })
        .collect();
    Audio { sample_rate: sr, samples }
}

#[test]
fn a_tone_that_rises_and_falls_is_one_event() {
    let ev = super::discover_audio(&swinging_tone(150.0, 70.0, 0.06), &DiscoverConfig::default());
    let e = ev.iter().max_by(|a, b| a.snr.total_cmp(&b.snr)).expect("an event");
    let (a, b) = (e.ridge.t[0], *e.ridge.t.last().unwrap());
    assert!(a < 15.0 && b > 135.0, "heard {a:.0}-{b:.0} s of 150");
    assert!(e.turns() && e.fit_span.is_some_and(|(p, q)| p >= a && q <= b && q - p < 100.0), "{:?}", e.fit_span);
}

#[test]
fn a_straight_pass_is_not_joined() {
    let f = Flyover { f0: 110.0, v: 60.0, d: 800.0, ta: 60.0, alt_frac: 0.7, mic_h: 1.5, reflect: 0.0, harmonics: vec![(1, 1.0), (2, 0.6), (3, 0.4)], c: C };
    let samples = f.render(4000, 120.0, 0.05, &mut Rng(3));
    let ev = super::discover_audio(&Audio { sample_rate: 4000, samples }, &DiscoverConfig::default());
    assert!(!ev.is_empty() && ev.iter().all(|e| !e.turns()), "{:?}", ev.iter().map(|e| (e.fit_span, e.fit.rmse_hz)).collect::<Vec<_>>());
}

#[test]
fn a_line_ends_where_the_plane_fades_not_where_the_wind_does() {
    let f = Flyover { f0: 110.0, v: 60.0, d: 500.0, ta: 35.0, alt_frac: 0.7, mic_h: 1.5, reflect: 0.0, harmonics: vec![(1, 1.0), (2, 0.6), (3, 0.4)], c: C };
    let mut rng = Rng(5);
    let plane = f.render(4000, 90.0, 0.0, &mut rng);
    // The plane is gone after 50 s; gusts follow, louder than the usual level at every pitch.
    let samples = plane.iter().enumerate().map(|(i, x)| {
        let t = i as f64 / 4000.0;
        let gust = if (50.0..65.0).contains(&t) { 2.0 } else { 1.0 };
        (if t < 50.0 { *x } else { 0.0 }) + (0.2 * gust * rng.gauss()) as f32
    });
    let ev = super::discover_audio(&Audio { sample_rate: 4000, samples: samples.collect() }, &DiscoverConfig::default());
    let e = ev.iter().max_by(|a, b| a.snr.total_cmp(&b.snr)).expect("an event");
    let (a, b) = (e.ridge.t[0], *e.ridge.t.last().unwrap());
    assert!(a < 5.0 && (48.0..53.0).contains(&b), "heard {a:.1}-{b:.1} s, the plane is there until 50 s");
}

#[test]
fn a_second_listen_only_when_nothing_was_heard() {
    let plane = Flyover { f0: 95.0, v: 60.0, d: 500.0, ta: 45.0, alt_frac: 0.7, mic_h: 1.5, reflect: 0.3, harmonics: vec![(1, 1.0), (2, 0.6)], c: C };
    let cfg = DiscoverConfig::default();
    let hear = |noise: f64, amp: f32| {
        let samples = plane.render(2500, 90.0, noise, &mut Rng(7919)).iter().map(|x| amp * x).collect();
        listen(&Audio { sample_rate: 2500, samples }, &cfg)
    };
    let clear = hear(0.5, 1.0);
    assert!(clear.events.iter().any(usable) && !clear.again && clear.cfg == cfg, "a clear plane is heard as before");
    assert!(!noisy(&clear.events), "it stands out");
    let faint = hear(5.0, 0.2);
    assert!(faint.events.iter().any(usable) && noisy(&faint.events), "noise nearly hides it");
    assert!(!noisy([]), "nothing heard is not noise");
    let buried = hear(1000.0, 1e-3);
    assert!(!buried.events.iter().any(usable) && !buried.again && buried.cfg == cfg, "noise alone is no plane");

    let c = again(&cfg).expect("not levelled yet");
    assert_eq!((c.front.local_octaves, c.params.min_snr), (AGAIN_OCTAVES, AGAIN_MIN_SNR));
    assert!(again(&c).is_none(), "levelled already");
    let mut strict = cfg.clone();
    strict.params.min_snr = 15.0;
    assert_eq!(again(&strict).unwrap().params.min_snr, 15.0, "a stricter setting is kept");
    let mut fainter = cfg.clone();
    fainter.params.min_snr = 3.0;
    assert_eq!(again(&fainter).unwrap().params.min_snr, 3.0, "asked for fainter tones: they are not dropped again");
}

/// A long muted part once became the usual level, and the pass beside it was lost (BUG-20261227-03).
#[test]
fn digital_silence_does_not_hide_a_pass() {
    let sr = 2000;
    let fly = flyover(110.0, 60.0, 800.0, 60.0, vec![(1, 1.0), (2, 0.6), (3, 0.4)]);
    let samples = fly.render(sr, 120.0, 0.4, &mut Rng(9));
    // The clearest pass: when it was nearest, counted from the start of the sound, and its note.
    let heard = |before: usize, after: usize| {
        let samples = [vec![0.0; before * sr as usize], samples.clone(), vec![0.0; after * sr as usize]].concat();
        let spec = crate::audio::FrontEnd::default().spectrogram(&Audio { sample_rate: sr, samples });
        let clearest = discover_with(&spec, &DiscoverParams::default()).into_iter().max_by(|a, b| a.snr.total_cmp(&b.snr));
        clearest.map(|e| (e.fit.best.t_cpa_arrive - before as f64, e.fit.best.f0, e.snr))
    };
    let alone = heard(0, 0).expect("the pass is heard without silence");
    for (before, after) in [(60, 60), (200, 10), (0, 300)] {
        let padded = heard(before, after).expect("the pass is heard beside silence");
        assert!((padded.0 - alone.0).abs() < 0.5 && (padded.1 / alone.1 - 1.0).abs() < 0.005 && padded.2 > 0.9 * alone.2, "{before} s and {after} s of silence: {padded:?} for {alone:?}");
    }
}
