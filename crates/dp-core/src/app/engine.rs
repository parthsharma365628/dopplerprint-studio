//! Which search looks for the spot. Everything around it (passes, flights, terrain, air, the chance check) is shared.

use serde::{Deserialize, Serialize};

use super::decoy::DecoyCheck;
use super::report::{Confidence, MIN_EVENT_Z};
use crate::search::geodoppler::MIN_SHARE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    /// Dopplerprint's own locked scoring of harmonics.
    #[default]
    Standard,
    /// The method of geodoppler (`search::geodoppler`).
    Geodoppler,
}

impl std::str::FromStr for Engine {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "standard" => Ok(Self::Standard),
            "geodoppler" => Ok(Self::Geodoppler),
            _ => Err(format!("\"{s}\" is not standard or geodoppler")),
        }
    }
}

/// Its answers need this many times the best score against other flights, and this many passes, to be sure.
const DECOY_RATIO: f64 = 1.2;
const SURE_PASSES: usize = 3;
/// Its rule without that check: this share better than the next flights.
const MARGIN: f64 = 0.15;

impl Engine {
    /// Weakest match of one pass that is still a match, in the engine's own score.
    pub fn min_event(self) -> f64 {
        match self {
            Self::Standard => MIN_EVENT_Z,
            Self::Geodoppler => MIN_SHARE,
        }
    }

    /// Alternatives are listed within this score gap of the best.
    pub fn window(self) -> f64 {
        match self {
            Self::Standard => super::report::MODE_WINDOW,
            Self::Geodoppler => 1.0,
        }
    }

    /// A flight at another time must score this much less than an answer worth `best`.
    pub fn rival_margin(self, best: f64) -> f64 {
        match self {
            Self::Standard => crate::search::global::AMBIGUITY_MARGIN,
            Self::Geodoppler => MARGIN * best.abs(),
        }
    }

    pub fn confidence(self, margin: Option<f64>, best: f64, passes: usize, decoy: Option<&DecoyCheck>) -> Confidence {
        let level = match self {
            Self::Standard => match margin {
                None => "high",
                Some(m) if m >= 6.0 => "high",
                Some(m) if m >= 2.0 => "medium",
                Some(_) => "low",
            },
            Self::Geodoppler => {
                let top = decoy.and_then(|d| d.scores.iter().flatten().copied().reduce(f64::max)).unwrap_or(0.0);
                if best <= 0.0 {
                    "low"
                } else if decoy.is_some() && passes >= SURE_PASSES && best >= DECOY_RATIO * top {
                    "high"
                } else if margin.is_none_or(|m| m >= MARGIN * (best - m)) {
                    "medium"
                } else {
                    "low"
                }
            }
        };
        Confidence { level: level.into(), margin }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geodoppler_is_never_sure_of_a_spot_without_brightness() {
        let level = |margin, best| Engine::Geodoppler.confidence(margin, best, 3, None).level;
        assert_eq!((level(None, 0.0), level(Some(0.5), -0.1)), ("low".into(), "low".into()));
        assert_eq!((level(None, 1.0), level(Some(0.05), 1.0)), ("medium".into(), "low".into()));
    }
}
