//! Which search looks for the spot. Everything around it (passes, flights, terrain, air, the chance check) is shared.

use serde::{Deserialize, Serialize};

use super::decoy::DecoyCheck;
use super::report::{Confidence, MIN_EVENT_Z};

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

/// A flight that was heard matches about as well as the straight pass fitted to the sound itself. This only stops clear
/// misfits; lucky fits are left to the chance check (docs/research/geodoppler_engine_2026-12-25.md).
const MIN_SHARE: f64 = 0.85;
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
                if decoy.is_some() && passes >= SURE_PASSES && best >= DECOY_RATIO * top {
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
