//! X AIR Edit's scene (`.scn`) and channel preset (`.chn`) files.
//!
//! No network and no interface: bytes in, values out, and back again.
//!
//! - [`Document`]: an open file. Lines that were not edited keep their exact bytes
//! - [`compare`]: what a file would change on the mixer, and what is risky about it
//! - [`format`]: how each value is spelled, and what the mixer calls it
//! - [`layout`]: which lines a file has, and which values are on each
//! - [`effects`]: the effect types, whose settings mean something different for each

pub mod compare;
mod document;
pub mod effects;
pub mod format;
pub mod layout;

pub use document::{BuildError, Document, EditError, Entry, FileError, Kind, LineProblem};

/// A value as the mixer sends and receives it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A position from 0.0 to 1.0.
    Float(f32),
    Int(i32),
    Text(String),
}
