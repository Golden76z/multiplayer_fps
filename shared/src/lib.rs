//! Shared types for the Maze Wars FPS: map format, UDP protocol, wire codec,
//! and tuning constants. Depended on by `server`, `client`, `editor`, `engine`.

pub mod config;
pub mod map;
pub mod proto;
pub mod wire;

pub use config::Stance;
pub use map::{Cell, MapFile};
pub use proto::{ClientMsg, EventKind, Header, Phase, PlayerState, ProjectileState, ServerMsg};
