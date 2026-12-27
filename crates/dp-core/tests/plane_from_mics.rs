//! `array::locate` on simulated passes, and the trick cases it must not be sure about.

use dp_core::array::mixup::mixup;
use dp_core::array::simulate::{Faults, Path, record};
use dp_core::array::{Curve, Outcome, Recording, Trust, Why, solve::locate};
use dp_core::sim::noise::Pcg;

const PASS: Path = Path { speed: 62.0, heading_deg: 75.0, height_m: 700.0, offset_m: 500.0, climb_mps: 0.0, turn_dps: 0.0, turn_from: 0.0 };
const THREE: [[f64; 3]; 3] = [[-500.0, -300.0, 0.0], [600.0, -350.0, 0.0], [-100.0, 650.0, 0.0]];

fn heard(paths: &[Path], mics: &[[f64; 3]], clocks: &[f64], lags: bool) -> Recording {
    record(paths, 84.0, mics, clocks, &Faults { lags, ..Default::default() }, &mut Pcg::new(5))
}

fn checked() -> Trust {
    Trust { clocks_checked: true, ..Default::default() }
}

#[test]
fn three_microphones_find_the_flight() {
    for lags in [false, true] {
        let Outcome::Located(f) = locate(&heard(&[PASS], &THREE, &[], lags), &Trust::default()) else { panic!("not located") };
        let at = PASS.at(f.t);
        assert!((f.east_m - at[0]).hypot(f.north_m - at[1]) < 60.0 && f.holds(at[0], at[1]), "{f:?} {at:?}");
        assert!((f.height_m - 700.0).abs() < 60.0 && f.height_known(), "{f:?}");
        assert!((f.speed() - 62.0).abs() < 1.5 && (f.heading_deg() - 75.0).abs() < 2.0, "{f:?}");
    }
}

#[test]
fn two_microphones_leave_both_sides_open() {
    let rec = heard(&[Path { heading_deg: 150.0, ..PASS }], &THREE[..2], &[], false);
    let Outcome::Several(f) = locate(&rec, &checked()) else { panic!("one answer from two microphones") };
    assert!(f.iter().any(|f| { let q = Path { heading_deg: 150.0, ..PASS }.at(f.t); (f.east_m - q[0]).hypot(f.north_m - q[1]) < 150.0 }), "{f:?}");
    // Nothing in two curves shows that the clocks agree.
    assert!(matches!(locate(&rec, &Trust::default()), Outcome::CantTell(Why::ClocksUnchecked, _)));
}

#[test]
fn a_few_arrival_times_do_not_vouch_for_the_clocks() {
    let mut rec = heard(&[Path { heading_deg: 150.0, ..PASS }], &THREE[..2], &[0.0, 5.0], true);
    let all = rec.lags.clone();
    assert!(!matches!(locate(&rec, &Trust::default()), Outcome::Located(_) | Outcome::Several(_)));
    for few in [vec![], all[..1].to_vec(), all[..5].to_vec()] {
        rec.lags = few;
        assert!(matches!(locate(&rec, &Trust::default()), Outcome::CantTell(Why::ClocksUnchecked | Why::NoStraightFlight, _)));
    }
    // Copies, times in a gap of a curve, and times against a microphone too sparse to use don't count either.
    let good = heard(&[Path { heading_deg: 150.0, ..PASS }], &THREE[..2], &[], true);
    assert!(good.arrivals_check_clocks(20));
    let refused = |f: &dyn Fn(&mut Recording)| {
        let mut r = good.clone();
        f(&mut r);
        assert!(!r.arrivals_check_clocks(20));
    };
    refused(&|r| r.lags = [vec![r.lags[0]; 5], vec![r.lags[r.lags.len() - 1]; 5]].concat());
    refused(&|r| {
        let (first, last) = (r.lags[0].t, r.lags[r.lags.len() - 1].t);
        let keep: Vec<bool> = r.curves[0].t.iter().map(|t| *t < first + 5.0 || *t > last - 5.0).collect();
        let mut k = keep.iter();
        r.curves[0].t.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        r.curves[0].f_hz.retain(|_| *k.next().unwrap());
    });
    refused(&|r| {
        r.mics.push([900.0, 900.0, 0.0]);
        r.curves.push(Curve { t: (0..10).map(|i| -30.0 + 6.0 * i as f64).collect(), f_hz: vec![80.0; 10] });
        r.lags.iter_mut().for_each(|l| l.b = 2);
    });
    assert!(matches!(locate(&good, &Trust::default()), Outcome::Several(_)));
}

#[test]
fn input_that_does_not_belong_together_is_refused() {
    let good = heard(&[PASS], &THREE, &[], true);
    let bad = |f: &dyn Fn(&mut Recording)| {
        let mut r = good.clone();
        f(&mut r);
        assert!(matches!(locate(&r, &Trust::default()), Outcome::CantTell(Why::BadInput, _)));
    };
    bad(&|r| { r.mics.pop(); });
    bad(&|r| r.lags[0].b = 7);
    bad(&|r| r.lags[0].b = 0);
    bad(&|r| { r.curves[1].f_hz.pop(); });
    bad(&|r| r.curves[2].t[3] = f64::NAN);
    bad(&|r| r.curves[0].f_hz[3] = 0.0);
}

#[test]
fn trick_cases_are_refused() {
    let misfit = |rec: &Recording| matches!(locate(rec, &Trust::default()), Outcome::CantTell(Why::NoStraightFlight, _));
    assert!(misfit(&heard(&[Path { turn_dps: 1.0, ..PASS }], &THREE, &[], false)), "a turn");
    assert!(misfit(&heard(&[PASS], &THREE, &[0.0, 6.0, -4.0], false)), "clocks seconds apart");
    assert!(misfit(&heard(&[PASS, Path { heading_deg: 200.0, speed: 80.0, ..PASS }], &THREE, &[], false)), "two aircraft");
}

#[test]
fn microphones_in_a_line_leave_both_sides_open() {
    let line = [[-700.0, 0.0, 0.0], [0.0, 0.0, 0.0], [700.0, 0.0, 0.0]];
    assert!(!matches!(locate(&heard(&[Path { heading_deg: 20.0, ..PASS }], &line, &[], false), &Trust::default()), Outcome::Located(_)));
}

#[test]
fn a_height_two_microphones_cannot_tell_is_not_given() {
    // Along the line through both, only the distance to the track shows, not the angle.
    let rec = heard(&[Path { heading_deg: 90.0, height_m: 1500.0, offset_m: 1500.0, ..PASS }], &[[-500.0, 0.0, 0.0], [500.0, 0.0, 0.0]], &[], true);
    match locate(&rec, &checked()) {
        Outcome::CantTell(..) => {}
        Outcome::Located(f) => assert!(!f.height_known(), "{f:?}"),
        Outcome::Several(f) => assert!(f.iter().all(|f| !f.height_known()), "{f:?}"),
    }
}

#[test]
fn too_little_sound_is_no_answer() {
    let mut rec = heard(&[PASS], &THREE, &[], false);
    rec.curves.iter_mut().skip(1).for_each(|c| { c.t.truncate(5); c.f_hz.truncate(5) });
    assert!(matches!(locate(&rec, &Trust::default()), Outcome::CantTell(Why::TooLittleHeard, _)));
}

/// BUG-20261227-02: with two places exchanged, a wrong flight can fit.
#[test]
fn mixed_up_places_are_noticed() {
    // Microphones 1 and 2 the same distance from 3: exchanging them mirrors the layout.
    const EVEN: [[f64; 3]; 3] = [[-323.0, -216.0, 0.0], [323.0, -216.0, 0.0], [65.0, 432.0, 0.0]];
    let answer = |rec: &Recording| match locate(rec, &checked()) {
        Outcome::Located(f) => Some(f.cost),
        Outcome::Several(f) => Some(f[0].cost),
        Outcome::CantTell(..) => None,
    };
    let (mut fooled, mut seen) = (0, 0);
    for heading_deg in [20.0, 75.0, 140.0, 215.0, 278.0, 330.0] {
        let right = heard(&[Path { heading_deg, height_m: 380.0, offset_m: 200.0, ..PASS }], &EVEN, &[], false);
        let cost = answer(&right).expect("the right places give an answer");
        assert!(!mixup(&right, &checked(), cost).is_some_and(|m| m.better), "{heading_deg}°: right places called mixed up");
        let mut wrong = right;
        wrong.mics.swap(0, 1);
        let Some(cost) = answer(&wrong) else { continue };
        fooled += 1;
        let said = mixup(&wrong, &checked(), cost).expect("an answer from exchanged places without a word");
        seen += usize::from(said.order == [1, 0, 2]);
    }
    assert!(fooled > 0 && seen == fooled, "{seen} of {fooled}");
}
