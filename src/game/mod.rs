//! Core Cooplex game loop, state, physics simulation, and step-by-step debugger.
//!
//! The logical tick interval defaults to `30` ms (`[30, 100]` ms at runtime, ~33.3 Hz).

pub mod debug;
pub mod live;
pub mod physics;
pub mod state;

pub use physics::step;
pub use state::{Direction, GameEvent, GameState, GameStatus, InputAction, PortEffect};
