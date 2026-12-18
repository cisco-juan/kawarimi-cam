//! App state shared by the view, the keyboard handler and the worker thread.

use std::sync::atomic::{AtomicBool, AtomicU8};
use std::sync::Arc;

use kawarimi_core::engine::Sensitivity;
use rune::{AppHandle, NativeSurface, Pixels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    Live,
    Seal,
    Kawarimi,
    Setup,
}

/// Everything the worker thread publishes to the UI (throttled to ~12 Hz).
#[derive(Clone, Debug)]
pub struct Hud {
    pub hands: usize,
    pub seal_score: f32,
    pub sealing: bool,
    pub seal_progress: f32,
    pub effect_active: bool,
    pub effect_t: f32,
    pub plate_locked: bool,
    pub plate_clean: bool,
    pub plate_coverage: f32,
    pub countdown: Option<f32>,
    pub fps: f32,
    pub hands_ms: f32,
    pub seg_ms: f32,
    pub coverage: f32,
    pub source: String,
    pub camera_label: String,
    pub cam_error: Option<String>,
    pub model_error: Option<String>,
    pub demo: bool,
    pub trigger_serial: u32,
    pub plate_serial: u64,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            hands: 0,
            seal_score: 0.0,
            sealing: false,
            seal_progress: 0.0,
            effect_active: false,
            effect_t: 0.0,
            plate_locked: false,
            plate_clean: false,
            plate_coverage: 0.0,
            countdown: None,
            fps: 0.0,
            hands_ms: 0.0,
            seg_ms: 0.0,
            coverage: 0.0,
            source: "Camera 0".into(),
            camera_label: "640×480".into(),
            cam_error: None,
            model_error: None,
            demo: false,
            trigger_serial: 0,
            plate_serial: 0,
        }
    }
}

/// Lock-free commands from the UI (and keyboard) to the worker thread.
pub struct Controls {
    pub show_skeleton: AtomicBool,
    pub mirror: AtomicBool,
    pub sensitivity: AtomicU8,
    pub trigger: AtomicBool,
    pub recapture: AtomicBool,
    pub retry_camera: AtomicBool,
}

impl Controls {
    pub fn new() -> Self {
        use std::sync::atomic::AtomicBool;
        let c = Self {
            show_skeleton: AtomicBool::new(true),
            mirror: AtomicBool::new(true),
            sensitivity: AtomicU8::new(Sensitivity::Normal.index()),
            trigger: AtomicBool::new(false),
            recapture: AtomicBool::new(false),
            retry_camera: AtomicBool::new(false),
        };
        c
    }
}

pub struct State {
    pub handle: AppHandle<State>,
    pub surface: NativeSurface,
    pub controls: Arc<Controls>,
    pub hud: Hud,
    pub show_skeleton: bool,
    pub mirror: bool,
    pub sensitivity: Sensitivity,
    /// Procedural log sprite as RGBA pixels for the effect card icon.
    pub log_pixels: Pixels,
    /// Latest background plate thumbnail (from the worker).
    pub plate_thumb: Pixels,
    pub plate_thumb_serial: u64,
    /// Set when launched with a named headless scene.
    pub scene: Option<SceneKind>,
    /// Windowed `--demo` mode (animated demo feed instead of the camera).
    pub demo_mode: bool,
    pub camera_index: u32,
    /// True for `--snap` / `--tree` / other Rune headless invocations.
    pub headless: bool,
}
