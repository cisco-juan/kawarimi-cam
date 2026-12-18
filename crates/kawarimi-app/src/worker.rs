//! Background worker: owns the camera + ONNX engine (or the animated demo player), pushes
//! composited frames into Rune's `NativeSurface`, and publishes a throttled HUD snapshot.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use kawarimi_core::camera::CameraFeed;
use kawarimi_core::demo::{DEMO_H, DEMO_W};
use kawarimi_core::demo_runtime::DemoRuntime;
use kawarimi_core::engine::{JutsuEngine, ProcessOptions, Sensitivity};
use kawarimi_core::sprites::SubstitutionKind;
use kawarimi_core::vcam::VcamService;
use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{AppHandle, NativeSurface, Pixels, Waker};

use crate::scenes::thumbnail_rgba;
use crate::state::{Controls, Hud, State};

#[derive(Clone, Copy, Debug)]
pub struct WorkerConfig {
    pub demo: bool,
    pub camera_index: u32,
}

pub fn spawn_worker(handle: AppHandle<State>, surface: NativeSurface, controls: Arc<Controls>, cfg: WorkerConfig, waker: Waker) {
    surface.set_waker(waker);
    let _ = thread::Builder::new().name("kawarimi-worker".into()).spawn(move || {
        if cfg.demo {
            run_demo(handle, surface, controls);
        } else {
            run_camera(handle, surface, controls, cfg.camera_index);
        }
    });
}

struct FramePusher {
    surface: NativeSurface,
    serial: u64,
    bgra: Vec<u8>,
}

impl FramePusher {
    fn new(surface: NativeSurface) -> Self {
        Self { surface, serial: 0, bgra: Vec::new() }
    }

    fn push(&mut self, frame: &kawarimi_core::frame::RgbFrame) {
        frame.write_bgra(&mut self.bgra);
        self.serial = self.serial.wrapping_add(1);
        let bytes = ByteFrame {
            width: frame.width as u32,
            height: frame.height as u32,
            format: Format::Bgra,
            color: ColorInfo::default(),
            planes: [self.bgra.clone(), Vec::new()],
        };
        let _ = self.surface.push_bytes(bytes, self.serial);
    }
}

fn publish(handle: &AppHandle<State>, hud: Hud, thumb: Option<(u32, u32, Vec<u8>)>) {
    let handle = handle.clone();
    handle.update(move |s, _tx| {
        s.hud = hud;
        if let Some((w, h, rgba)) = thumb {
            s.plate_thumb = Pixels::from_rgba(w, h, rgba);
            s.plate_thumb_serial = s.plate_thumb_serial.wrapping_add(1).max(1);
        }
    });
}

/// Start the virtual-camera service at the processed frame size, honoring the optional
/// `KAWARIMI_VCAM_DEVICE` override (useful to force a specific `/dev/videoN`).
fn start_vcam(width: usize, height: usize) -> VcamService {
    match std::env::var_os("KAWARIMI_VCAM_DEVICE") {
        Some(device) => VcamService::start_with_device(width, height, Some(PathBuf::from(device))),
        None => VcamService::start(width, height),
    }
}

fn run_camera(handle: AppHandle<State>, surface: NativeSurface, controls: Arc<Controls>, index: u32) {
    let mut pusher = FramePusher::new(surface);
    let mut base_hud = Hud { source: format!("Camera {index}"), camera_label: "…".into(), demo: false, ..Hud::default() };
    loop {
        let mut cam = match CameraFeed::open(index) {
            Ok(c) => c,
            Err(e) => {
                base_hud.cam_error = Some(e);
                base_hud.plate_locked = false;
                base_hud.sealing = false;
                base_hud.hands = 0;
                publish(&handle, base_hud.clone(), None);
                thread::sleep(Duration::from_millis(700));
                controls.retry_camera.swap(false, Ordering::Relaxed);
                continue;
            }
        };
        base_hud.cam_error = None;
        base_hud.camera_label = format!("{}×{}", cam.width, cam.height);

        let engine_built = JutsuEngine::new(2, 4, cam.width as usize, cam.height as usize);
        let mut engine = match engine_built {
            Ok(e) => e,
            Err(e) => {
                base_hud.model_error = Some(e);
                publish(&handle, base_hud.clone(), None);
                thread::sleep(Duration::from_millis(1200));
                controls.retry_camera.swap(false, Ordering::Relaxed);
                continue;
            }
        };
        base_hud.model_error = None;
        let vcam = start_vcam(cam.width as usize, cam.height as usize);

        // Publish an immediate "warming up" HUD so the UI stops showing stale errors.
        publish(&handle, base_hud.clone(), None);

        let mut hud = base_hud.clone();
        let mut fps_ema = 30.0f32;
        let mut last = Instant::now();
        let mut last_pub = Instant::now() - Duration::from_secs(1);
        let mut trigger_serial = 0u32;
        let mut thumb_serial = 0u64;
        let mut errors = 0u32;
        let started_at = Instant::now();
        let mut auto_recapture_done = false;
        let mut last_vcam_active = false;
        let mut last_vcam_device = String::new();
        let mut last_vcam_error: Option<String> = None;

        loop {
            vcam.set_enabled(controls.virtual_camera.load(Ordering::Relaxed));
            if controls.recapture.swap(false, Ordering::Relaxed) {
                engine.begin_recapture();
                thumb_serial = 0; // allow re-sending the new plate thumbnail
            }
            // First-run onboarding: once the matte is warm, ask the user to step out of frame so
            // a clean background plate is captured before they cast the jutsu.
            if !auto_recapture_done && engine.has_matte() && started_at.elapsed() >= Duration::from_millis(900) {
                auto_recapture_done = true;
                if !engine.background().is_locked() && engine.background().countdown.is_none() {
                    engine.begin_recapture();
                }
            }
            let frame = match cam.next_frame() {
                Ok(f) => f,
                Err(e) => {
                    errors += 1;
                    if errors >= 20 {
                        base_hud.cam_error = Some(e);
                        base_hud.sealing = false;
                        base_hud.effect_active = false;
                        publish(&handle, base_hud.clone(), None);
                        break; // reopen camera + engine in the outer loop
                    }
                    thread::sleep(Duration::from_millis(25));
                    continue;
                }
            };
            errors = 0;
            let now = Instant::now();
            let dt = (now - last).as_secs_f32().clamp(0.001, 0.2);
            last = now;
            fps_ema += (dt.recip().clamp(1.0, 90.0) - fps_ema) * 0.06;

            let opts = ProcessOptions {
                mirror: controls.mirror.load(Ordering::Relaxed),
                show_skeleton: controls.show_skeleton.load(Ordering::Relaxed),
                sensitivity: Sensitivity::from_u8(controls.sensitivity.load(Ordering::Relaxed)),
                substitution_kind: SubstitutionKind::from_u8(controls.substitution_kind.load(Ordering::Relaxed)),
                max_hands: 2,
                custom_sprite: controls.custom_sprite_snapshot(),
            };
            if controls.trigger.swap(false, Ordering::Relaxed) {
                engine.request_trigger();
            }
            if controls.trigger_clones.swap(false, Ordering::Relaxed) {
                engine.request_clone_trigger();
            }
            let out = engine.process(frame, dt, &opts);
            pusher.push(&out.frame);
            // Meeting participants see the true (unmirrored) orientation; the local preview keeps
            // the selfie mirror selected by the user.
            if opts.mirror {
                let unmirrored = out.frame.flip_horizontal();
                vcam.submit(&unmirrored);
            } else {
                vcam.submit(&out.frame);
            }
            let vs = vcam.status();
            let vs_device = vs.device.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let vcam_changed = last_vcam_active != vs.active
                || last_vcam_device != vs_device
                || last_vcam_error != vs.error;

            if out.triggered {
                trigger_serial = trigger_serial.wrapping_add(1);
            }
            let bg = engine.background();
            let lock_serial = bg.lock_serial;
            let mut thumb = None;
            if let Some(p) = bg.plate() {
                if lock_serial != thumb_serial {
                    thumb_serial = lock_serial;
                    thumb = Some((160, 120, thumbnail_rgba(&p.frame(), 160, 120)));
                }
            }
            let important = out.triggered
                || hud.effect_active != out.effect_active
                || hud.effect_clones != out.effect_clones
                || hud.plate_locked != out.plate_locked
                || hud.sealing != out.seal.sealing
                || hud.clone_sealing != out.clone_seal.sealing
                || hud.countdown.is_some() != out.countdown.is_some()
                || hud.cam_error.is_some()
                || vcam_changed;
            if important || last_pub.elapsed() >= Duration::from_millis(80) {
                last_pub = Instant::now();
                if out.seg_ms > 0.0 {
                    hud.seg_ms = out.seg_ms;
                }
                hud.hands = out.hands_seen;
                hud.seal_score = out.seal.score;
                hud.sealing = out.seal.sealing;
                hud.seal_progress = out.seal.progress;
                hud.clone_sealing = out.clone_seal.sealing;
                hud.clone_progress = out.clone_seal.progress;
                hud.clone_score = out.clone_seal.score;
                hud.effect_active = out.effect_active;
                hud.effect_clones = out.effect_clones;
                hud.effect_t = out.effect_t;
                hud.plate_locked = out.plate_locked;
                hud.plate_clean = out.plate_clean;
                hud.plate_coverage = out.plate_coverage;
                hud.countdown = out.countdown;
                hud.fps = fps_ema;
                hud.hands_ms = out.hands_ms;
                hud.coverage = out.coverage;
                hud.source = format!("Camera {index}");
                hud.camera_label = base_hud.camera_label.clone();
                hud.cam_error = None;
                hud.model_error = None;
                hud.demo = false;
                hud.trigger_serial = trigger_serial;
                hud.plate_serial = lock_serial;
                last_vcam_active = vs.active;
                last_vcam_device = vs_device.clone();
                last_vcam_error = vs.error.clone();
                hud.vcam_active = vs.active;
                hud.vcam_device = vs_device;
                hud.vcam_error = vs.error;
                publish(&handle, hud.clone(), thumb);
            }
        }
    }
}

fn run_demo(handle: AppHandle<State>, surface: NativeSurface, controls: Arc<Controls>) {
    let mut pusher = FramePusher::new(surface);
    let mut runtime = DemoRuntime::new();
    let mut hud = Hud {
        source: "Demo feed".into(),
        camera_label: "640×480".into(),
        demo: true,
        plate_locked: true,
        plate_clean: true,
        plate_coverage: 1.0,
        coverage: 0.33,
        ..Hud::default()
    };
    let mut fps_ema = 30.0f32;
    let mut last = Instant::now();
    let mut last_pub = Instant::now() - Duration::from_secs(1);
    let mut trigger_serial = 0u32;
    let mut thumb_sent = false;
    let vcam = start_vcam(DEMO_W, DEMO_H);
    let mut last_vcam_active = false;
    let mut last_vcam_device = String::new();
    let mut last_vcam_error: Option<String> = None;

    loop {
        vcam.set_enabled(controls.virtual_camera.load(Ordering::Relaxed));
        if controls.recapture.swap(false, Ordering::Relaxed) {
            runtime.begin_recapture();
        }
        if controls.trigger.swap(false, Ordering::Relaxed) {
            runtime.trigger_now();
        }
        if controls.trigger_clones.swap(false, Ordering::Relaxed) {
            runtime.trigger_clones_now();
        }
        runtime.set_custom_sprite(controls.custom_sprite_snapshot());
        runtime.show_skeleton(controls.show_skeleton.load(Ordering::Relaxed));
        runtime.set_kind(SubstitutionKind::from_u8(controls.substitution_kind.load(Ordering::Relaxed)));

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().clamp(0.001, 0.08);
        last = now;
        fps_ema += (dt.recip().clamp(1.0, 60.0) - fps_ema) * 0.06;

        let out = runtime.tick(dt);
        // Submit before mirroring: remote meeting participants see the true orientation while the
        // local preview keeps the optional selfie mirror.
        vcam.submit(&out.frame);
        let frame = if controls.mirror.load(Ordering::Relaxed) { out.frame.flip_horizontal() } else { out.frame };
        pusher.push(&frame);
        let vs = vcam.status();
        let vs_device = vs.device.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let vcam_changed = last_vcam_active != vs.active
            || last_vcam_device != vs_device
            || last_vcam_error != vs.error;
        if out.triggered {
            trigger_serial = trigger_serial.wrapping_add(1);
        }
        let important = out.triggered
            || hud.effect_active != out.effect_active
            || hud.effect_clones != out.effect_clones
            || hud.sealing != out.seal.sealing
            || hud.clone_sealing != out.clone_seal.sealing
            || hud.countdown.is_some() != out.countdown.is_some()
            || vcam_changed;
        if important || last_pub.elapsed() >= Duration::from_millis(80) {
            last_pub = Instant::now();
            hud.hands = out.hands.len();
            hud.seal_score = out.seal.score;
            hud.sealing = out.seal.sealing;
            hud.seal_progress = out.seal.progress;
            hud.clone_sealing = out.clone_seal.sealing;
            hud.clone_progress = out.clone_seal.progress;
            hud.clone_score = out.clone_seal.score;
            hud.effect_active = out.effect_active;
            hud.effect_clones = out.effect_clones;
            hud.effect_t = out.effect_t;
            hud.plate_locked = out.plate_ok;
            hud.plate_clean = true;
            hud.plate_coverage = 1.0;
            hud.countdown = out.countdown;
            hud.fps = fps_ema;
            hud.coverage = 0.33;
            hud.trigger_serial = trigger_serial;
            hud.plate_serial = 1;
            last_vcam_active = vs.active;
            last_vcam_device = vs_device.clone();
            last_vcam_error = vs.error.clone();
            hud.vcam_active = vs.active;
            hud.vcam_device = vs_device;
            hud.vcam_error = vs.error;
            let thumb = if !thumb_sent {
                thumb_sent = true;
                Some((160, 120, crate::scenes::demo_plate_thumb()))
            } else {
                None
            };
            publish(&handle, hud.clone(), thumb);
        }
        // Pace the demo at ~30 fps.
        let elapsed = now.elapsed();
        if elapsed < Duration::from_millis(30) {
            thread::sleep(Duration::from_millis(30) - elapsed);
        }
    }
}
