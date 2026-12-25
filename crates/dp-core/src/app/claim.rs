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
/// Largest claim (km) worth checking, about the size of Texas: nearly any answer fits a wider one.
pub const MAX_KM: f64 = 600.0;
/// A claim this far (km) outside the 90% region doesn't fit. No phone recording with the start time right to 10 s was placed
/// more than 3 km off (docs/research/region_2026-12-25.md).
const FAR_KM: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    Consistent,
    DoesNotFit,
    CantTell,
}

/// Where someone says it was.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Claimed {
    /// Its radius is how exact the claim is. For a box, the circle around it.
    pub place: Area,
    /// West, south, east, north, when the claim is a box: that is what counts then, not the circle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
}

impl Claimed {
    /// How far (m) a point lies outside it; 0 inside.
    fn outside_m(&self, lat: f64, lon: f64) -> f64 {
        match self.bbox {
            Some([w, s, e, n]) => distance_m(lat, lon, lat.clamp(s, n), lon.clamp(w, e)),
            None => (distance_m(lat, lon, self.place.lat, self.place.lon) - self.place.radius_km * 1000.0).max(0.0),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Claim {
    pub fit: Fit,
    #[serde(flatten)]
    pub claimed: Claimed,
    /// From the claimed area to the 90% region (km); 0 when they overlap, `None` without a trusted answer.
    pub distance_km: Option<f64>,
    pub message: String,
}

pub fn judge(rep: &Report, region: Option<&Inside>, claimed: Claimed) -> Claim {
    let trusted = region.filter(|r| rep.status == Status::Found && !r.0.is_empty());
    let distance_km = trusted.map(|r| {
        let edge = |c: &albers::Cell| {
            let (lat, lon) = albers::inverse(c.center());
            claimed.outside_m(lat, lon) - f64::from(c.step_m) * std::f64::consts::FRAC_1_SQRT_2
        };
        (r.0.iter().map(edge).fold(f64::INFINITY, f64::min) / 1000.0).max(0.0)
    });
    let (fit, message) = match distance_km {
        Some(0.0) => (Fit::Consistent, "The aircraft heard fit the logged flights at the claimed place and time. This does not prove the claim: it only means nothing here speaks against it.".into()),
        Some(d) if d >= FAR_KM => (Fit::DoesNotFit, format!("The aircraft heard fit a place {d:.0} km outside the claimed area instead.")),
        Some(d) => (Fit::CantTell, format!("The best fit is {d:.1} km outside the claimed area, which is too close to call.")),
        None if rep.status == Status::Found => (Fit::CantTell, "There is no measured 90% area to compare the claim with. The standard engine gives one.".into()),
        None => (Fit::CantTell, "No trusted match was found, and that alone says nothing about the claim: planes can be missing from the flight log, or too faint to hear.".into()),
    };
    Claim { fit, claimed, distance_km, message }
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
        judge(&rep, Some(&Inside([cell].into())), Claimed { place, bbox: None })
    }

    #[test]
    fn a_box_counts_as_a_box() {
        let cell = Cell { ix: -80_000, iy: 80_000, step_m: 25 };
        let (lat, lon) = albers::inverse(cell.center());
        let mut rep = Report::new("a.wav");
        rep.status = Status::Found;
        // A long box whose south side is 7 km north of the region, well inside the circle around it.
        let south = lat + 7.0 / 111.0;
        let bbox = [lon - 0.5, south, lon + 0.5, south + 0.1];
        let place = Area { lat: south + 0.05, lon, radius_km: 45.0, label: String::new() };
        assert_eq!(judge(&rep, Some(&Inside([cell].into())), Claimed { place, bbox: Some(bbox) }).fit, Fit::DoesNotFit);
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
