//! Candidate search: CPA tables → event/flight association → joint locked scoring → refinement.
//! Stage design: see docs/ARCHITECTURE.md#search.

pub mod backend;
pub mod calibration;
pub mod catalog;
mod drift;
mod fixed;
pub mod geodoppler;
pub mod global;
#[cfg(feature = "cuda")]
mod gpu;
pub mod hypothesis;
pub mod job;
pub mod keep;
pub mod likelihood;
pub mod locate;
pub mod modes;
pub mod path;
pub mod pipeline;
pub mod power_llr;
pub mod score;
pub mod silence;
pub mod surface;
mod sweep;
pub mod together;
pub mod wander;

pub use backend::{Backend, Scorer, card, device};
pub use catalog::{Catalog, MemCatalog};
pub use hypothesis::{AssocParams, EventSpec};
pub use locate::{Ears, Sound, locate, locate_watched};
pub use pipeline::{Region, SearchInput, SearchParams, SearchResult, search, search_watched};
