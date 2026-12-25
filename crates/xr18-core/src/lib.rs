//! Everything needed to talk to a Behringer X AIR mixer, with no UI attached.
//!
//! - [`osc`]: the wire format
//! - [`params`]: every parameter this app may read or write, with its type and range
//! - [`meters`]: decoding of meter packets
//! - [`session`]: a live, self-healing connection
//! - [`discovery`]: finding mixers on the local network

pub mod discovery;
pub mod meters;
pub mod osc;
pub mod pace;
pub mod params;
pub mod scale;
pub mod session;

/// UDP port every X AIR mixer listens on.
pub const MIXER_PORT: u16 = 10024;
