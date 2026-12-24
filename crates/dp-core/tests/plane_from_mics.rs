//! `array::locate` on simulated passes, and the trick cases it must not be sure about.

use dp_core::array::simulate::{Faults, Path, record};
use dp_core::array::{Outcome, Recording, Trust, Why, solve::locate};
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
