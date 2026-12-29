//! Ядро игры «Cooplex на двоих»: правила, уровни, бот и генератор. Без графики, звука и сети.

pub mod bot;
pub mod generator;
pub mod level;
pub mod rng;
pub mod world;

pub use level::Level;
pub use world::*;
