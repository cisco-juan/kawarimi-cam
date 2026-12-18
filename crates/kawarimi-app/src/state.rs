//! App state shared by the view, the keyboard handler and the worker thread.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use kawarimi_core::sprites::SubstitutionKind;
use rune::{AppHandle, NativeSurface, Pixels};

use crate::custom_image;
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    Live,
    Seal,
    Kawarimi,
    Setup,
    Clones,
}

/// Everything the worker thread publishes to the UI (throttled to ~12 Hz).
#[derive(Clone, Debug)]
pub struct Hud {
    pub hands: usize,
    pub seal_score: f32,
    pub sealing: bool,
    pub seal_progress: f32,
    pub clone_sealing: bool,
    pub clone_progress: f32,
    pub clone_score: f32,
    pub effect_active: bool,
    pub effect_clones: bool,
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
    pub vcam_active: bool,
    pub vcam_device: String,
    pub vcam_error: Option<String>,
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
            clone_sealing: false,
            clone_progress: 0.0,
            clone_score: 0.0,
            effect_active: false,
            effect_clones: false,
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
            vcam_active: false,
            vcam_device: String::new(),
            vcam_error: None,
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
    pub substitution_kind: AtomicU8,
    pub trigger: AtomicBool,
    pub trigger_clones: AtomicBool,
    pub recapture: AtomicBool,
    pub retry_camera: AtomicBool,
    pub virtual_camera: AtomicBool,
    /// Fitted 384x384 RGBA8 custom sprite shared with the worker (`None` clears it).
    pub custom_sprite: std::sync::Mutex<Option<Arc<Vec<u8>>>>,
}

impl Controls {
    pub fn new(settings: &Settings) -> Self {
        Self {
            show_skeleton: AtomicBool::new(settings.show_skeleton),
            mirror: AtomicBool::new(settings.mirror),
            sensitivity: AtomicU8::new(settings.sensitivity.index()),
            substitution_kind: AtomicU8::new(settings.substitution_kind.index()),
            trigger: AtomicBool::new(false),
            trigger_clones: AtomicBool::new(false),
            recapture: AtomicBool::new(false),
            retry_camera: AtomicBool::new(false),
            virtual_camera: AtomicBool::new(settings.virtual_camera),
            custom_sprite: std::sync::Mutex::new(None),
        }
    }

    /// Replace the fitted custom-sprite buffer visible to the worker thread.
    pub fn set_custom_sprite(&self, bytes: Option<Vec<u8>>) {
        if let Ok(mut slot) = self.custom_sprite.lock() {
            *slot = bytes.map(Arc::new);
        }
    }

    /// Snapshot the shared custom-sprite buffer (cheap `Arc` clone).
    pub fn custom_sprite_snapshot(&self) -> Option<Arc<Vec<u8>>> {
        self.custom_sprite.lock().ok().and_then(|slot| slot.clone())
    }
}

pub struct State {
    pub handle: AppHandle<State>,
    pub surface: NativeSurface,
    pub controls: Arc<Controls>,
    pub hud: Hud,
    /// Current user preferences (single source of truth for the UI; `Controls` mirrors them to
    /// the worker thread and every change is persisted to disk).
    pub settings: Settings,
    /// True while the settings modal is open.
    pub settings_open: bool,
    /// Pre-rendered substitution sprites as RGBA pixels, indexed by `SubstitutionKind::index()`.
    /// Entry 5 (Custom) is the fitted user image or the placeholder while none is loaded.
    pub kind_pixels: Vec<Pixels>,
    /// Fitted 384x384 RGBA8 bytes of the current custom image, if loaded.
    pub custom_fitted: Option<Vec<u8>>,
    /// Last custom-image upload/startup error to show in the settings modal.
    pub custom_error: Option<String>,
    /// Latest background plate thumbnail (from the worker).
    pub plate_thumb: Pixels,
    pub plate_thumb_serial: u64,
    /// Shared progress/result of the one-click v4l2loopback module loader (pkexec subprocess).
    pub vcam_setup: Arc<Mutex<VcamSetup>>,
    /// Set when launched with a named headless scene.
    pub scene: Option<SceneKind>,
    /// Windowed `--demo` mode (animated demo feed instead of the camera).
    pub demo_mode: bool,
    pub camera_index: u32,
    /// True for `--snap` / `--tree` / other Rune headless invocations.
    pub headless: bool,
}

/// Status of the one-click `modprobe v4l2loopback` helper launched from the settings modal.
#[derive(Clone, Debug, Default)]
pub struct VcamSetup {
    pub running: bool,
    pub result: Option<Result<(), String>>,
}

fn lock_setup(setup: &Mutex<VcamSetup>) -> std::sync::MutexGuard<'_, VcamSetup> {
    setup.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Run `pkexec sh -c "<modprobe …>"` once; the polkit agent asks the user for a password.
fn run_vcam_setup() -> Result<(), String> {
    let output = std::process::Command::new("pkexec")
        .arg("sh")
        .arg("-c")
        .arg(kawarimi_core::vcam::modprobe_shell_command())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else if !stdout.trim().is_empty() {
        stdout.trim().to_string()
    } else {
        format!("pkexec exited with {}", output.status)
    };
    Err(detail)
}

/// Start the one-click module loader if it is not already running. The background thread stores
/// its outcome in `s.vcam_setup` and wakes the UI.
pub fn start_vcam_setup(s: &mut State) {
    let setup = Arc::clone(&s.vcam_setup);
    {
        let mut guard = lock_setup(&setup);
        if guard.running {
            return;
        }
        guard.running = true;
        guard.result = None;
    }
    let handle = s.handle.clone();
    let setup_for_thread = Arc::clone(&setup);
    let spawned = std::thread::Builder::new()
        .name("vcam-setup".into())
        .spawn(move || {
            let result = run_vcam_setup();
            {
                let mut guard = lock_setup(&setup_for_thread);
                guard.running = false;
                guard.result = Some(result);
            }
            handle.update(|_s, _tx| {});
        });
    if let Err(e) = spawned {
        let mut guard = lock_setup(&setup);
        guard.running = false;
        guard.result = Some(Err(e.to_string()));
    }
}

impl State {
    /// Persist the current preferences; failures are logged and never fatal.
    pub fn persist_settings(&self) {
        if let Err(e) = self.settings.save() {
            eprintln!("{}", crate::i18n::save_failed(self.settings.language, Settings::path().display(), e));
        }
    }

    /// Publish a custom-image change everywhere: the worker slot, the Custom preview pixels,
    /// the selected-kind atomic, the persisted settings and disk.
    pub fn publish_custom_image(&mut self, path: Option<String>, fitted: Option<Vec<u8>>, kind: Option<SubstitutionKind>) {
        self.custom_fitted = fitted;
        self.controls.set_custom_sprite(self.custom_fitted.clone());
        let idx = SubstitutionKind::Custom.index() as usize;
        self.kind_pixels[idx] = match &self.custom_fitted {
            Some(bytes) => custom_image::fitted_pixels(bytes),
            None => custom_image::placeholder_pixels(),
        };
        self.settings.custom_image = path;
        if let Some(kind) = kind {
            self.settings.substitution_kind = kind;
        }
        self.controls.substitution_kind.store(self.settings.substitution_kind.index(), Ordering::Relaxed);
        self.persist_settings();
    }

    /// Load `path` as the custom substitution image and select the Custom kind. On failure the
    /// previous image/kind stay untouched and `custom_error` carries a localized message.
    pub fn upload_custom_image(&mut self, path: &Path) -> Result<(), String> {
        let absolute = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        match custom_image::load_fitted(&absolute) {
            Ok((fitted, _pixels)) => {
                self.custom_error = None;
                self.publish_custom_image(
                    Some(absolute.display().to_string()),
                    Some(fitted),
                    Some(SubstitutionKind::Custom),
                );
                Ok(())
            }
            Err(e) => {
                self.custom_error = Some(crate::i18n::custom_image_load_failed(self.settings.language, &e));
                Err(e)
            }
        }
    }

    /// Clear the custom image and its preview; if Custom is selected, fall back to the Log kind.
    pub fn remove_custom_image(&mut self) {
        self.custom_error = None;
        let next_kind = if self.settings.substitution_kind == SubstitutionKind::Custom {
            Some(SubstitutionKind::Log)
        } else {
            None
        };
        self.publish_custom_image(None, None, next_kind);
    }
}
