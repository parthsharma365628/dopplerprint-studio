//! Whether a recording fits where someone says it was made. "Doesn't fit" is only said when a trusted answer lies far
//! from the claim; everything short of that is "can't tell", because a quiet or missing flight log, or a plane that was
//! never logged, looks just like a false claim.

use super::place::Area;
use super::report::{Report, Status};
use crate::eval::distance_m;
use crate::geo::albers;

use super::posterior::Inside;

/// How exact a claim given as coordinates, and one given as a place name, is taken to be (km).
pub const POINT_KM: f64 = 0.25;
pub const PLACE_KM: f64 = 5.0;
/// A claim this far (km) outside the 90% region doesn't fit. No phone recording with the right start time was placed
/// more than 3 km off (docs/research/region_2026-12-25.md).
const FAR_KM: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    Consistent,
    DoesNotFit,
    CantTell,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Claim {
    pub fit: Fit,
    /// The claimed place; its radius is how exact the claim is.
    pub place: Area,
    /// From the claimed area to the 90% region (km); 0 when they overlap, `None` without a trusted answer.
    pub distance_km: Option<f64>,
    pub message: String,
}

pub fn judge(rep: &Report, region: Option<&Inside>, place: Area) -> Claim {
    let trusted = region.filter(|r| rep.status == Status::Found && !r.0.is_empty());
    let distance_km = trusted.map(|r| {
        let edge = |c: &albers::Cell| {
            let (lat, lon) = albers::inverse(c.center());
            distance_m(lat, lon, place.lat, place.lon) - f64::from(c.step_m) * std::f64::consts::FRAC_1_SQRT_2
        };
        (r.0.iter().map(edge).fold(f64::INFINITY, f64::min) / 1000.0 - place.radius_km).max(0.0)
    });
    let (fit, message) = match distance_km {
        Some(0.0) => (Fit::Consistent, "The aircraft heard fit the logged flights at the claimed place and time. This does not prove the claim: it only means nothing here speaks against it.".into()),
        Some(d) if d >= FAR_KM => (Fit::DoesNotFit, format!("The aircraft heard fit a place {d:.0} km outside the claimed area instead.")),
        Some(d) => (Fit::CantTell, format!("The best fit is {d:.1} km outside the claimed area, which is too close to call.")),
        None if rep.status == Status::Found => (Fit::CantTell, "There is no measured 90% area to compare the claim with. The standard engine gives one.".into()),
        None => (Fit::CantTell, "No trusted match was found, and that alone says nothing about the claim: planes can be missing from the flight log, or too faint to hear.".into()),
    };
    Claim { fit, place, distance_km, message }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::albers::Cell;

    /// A claim `km` north of a one-cell region.
    fn claim(status: Status, km: f64, radius_km: f64) -> Claim {
        let cell = Cell { ix: -80_000, iy: 80_000, step_m: 25 };
        let (lat, lon) = albers::inverse(cell.center());
        let mut rep = Report::new("a.wav");
        rep.status = status;
        let place = Area { lat: lat + km / 111.0, lon, radius_km, label: String::new() };
        judge(&rep, Some(&Inside([cell].into())), place)
    }

    #[test]
    fn a_claim_fits_only_a_trusted_answer_at_that_place() {
        assert_eq!(claim(Status::Found, 0.2, POINT_KM).fit, Fit::Consistent);
        assert_eq!(claim(Status::Found, 4.0, PLACE_KM).fit, Fit::Consistent);
        assert_eq!(claim(Status::Inconclusive, 0.0, PLACE_KM).fit, Fit::CantTell);
    }

    #[test]
    fn a_near_miss_is_not_called_false() {
        let c = claim(Status::Found, 3.0, POINT_KM);
        assert!(c.fit == Fit::CantTell && c.distance_km.is_some_and(|d| (2.6..2.8).contains(&d)), "{c:?}");
        assert_eq!(claim(Status::Found, 6.0, POINT_KM).fit, Fit::DoesNotFit);
        assert_eq!(claim(Status::Inconclusive, 60.0, POINT_KM).fit, Fit::CantTell);
    }
}
