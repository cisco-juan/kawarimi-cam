//! Domain core for Kawarimi Cam: camera capture, hand landmarks, seal gesture recognition,
//! background plate capture, and the substitution-jutsu compositor. No UI dependencies.

pub mod draw;
pub mod frame;
pub mod gesture;
pub mod hand;
pub mod models;
pub mod camera;
pub mod background;
pub mod sprites;
pub mod effect;
mod clones;
pub mod demo;
pub mod engine;
pub mod demo_runtime;
pub mod matte;
pub mod vcam;
