//! ModCheckpoint core: content-addressed snapshots of game mod folders with safe restore.
//!
//! Safety principles (enforced here, not in the UI):
//! * Only folders the user explicitly selected are read or written.
//! * Symbolic links, junctions and other reparse points are never followed or written through.
//! * Every restore verifies the backup first, takes a safety checkpoint of the current state,
//!   writes each file atomically (temp file → verify → rename) and verifies the result.
//! * An interrupted restore leaves a journal so it can be undone on next start.
//! * Nothing in the user's folders is deleted unless it is recoverable from a checkpoint.

pub mod archive;
pub mod db;
pub mod engine;
pub mod error;
pub mod model;
pub mod paths;
pub mod process;
pub mod scan;
pub mod selftest;
pub mod steam;
pub mod store;
pub mod system;
pub mod templates;
pub mod textdiff;

pub use engine::{Engine, NewFolder, NewGame, NoProgress, Progress, RestoreOptions};
pub use error::{Error, Result};
