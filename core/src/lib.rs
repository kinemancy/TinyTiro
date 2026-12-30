//! TinyTiro shared core: curated language catalogue, generated model manifest,
//! per-user config, model store (download/verify/install/remove/migrate), the
//! warm tinyasr transcription engine, and setup-only tinylid calibration.

#[allow(unused_extern_crates)]
extern crate tinyasr as _;

pub mod c_api;
pub mod catalog;
pub mod config;
pub mod core;
pub mod engine;
mod ffi;
pub mod lid;
pub mod store;

pub use catalog::{LanguageEntry, Manifest, Pack, SharedFile};
pub use config::Config;
pub use core::Core;
pub use engine::{Engine, TranscribeOutcome};
pub use lid::{CalibrationCandidate, CalibrationResult};
