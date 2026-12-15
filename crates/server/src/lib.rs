//! World instance server.
//!
//! A server runs **one** world instance. The same code runs:
//! - as a dedicated server (`factory-server`),
//! - embedded in the client for solo play (listening on 127.0.0.1 only),
//! - embedded in the client to host a LAN game.
//!
//! The client therefore always goes through the same network path, solo included.

pub mod discovery;
pub mod net;
pub mod world;

pub use net::{ServerConfig, ServerHandle, start_in_background};
