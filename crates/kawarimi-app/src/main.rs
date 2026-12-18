//! Kawarimi Cam — camera effects with Rune. v0.1 ships one effect: the substitution jutsu
//! (join index + middle fingers into a seal, hold it, and a log replaces you in the room).

#![forbid(unsafe_code)]

mod custom_image;
mod scenes;
mod settings;
mod state;
mod i18n;
mod ui;
mod worker;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use kawarimi_core::camera::CameraFeed;
use kawarimi_core::engine::{probe_image_effect, JutsuEngine, Sensitivity};
use kawarimi_core::frame::RgbFrame;
use kawarimi_core::gesture::seal_features;
use kawarimi_core::models::HandLandmarker;
use kawarimi_core::sprites::{SubstitutionKind, SubstitutionSprite};
use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{App, AppHandle, AppSpec, Key, KeyEvent, NativeSurface, Pixels, Tx, WindowOptions};

use crate::settings::Settings;
use crate::state::{Controls, Hud, SceneKind, State, VcamSetup};
use crate::worker::WorkerConfig;

const HELP: &str = "\
Kawarimi Cam — efectos de cámara jutsu creados con Rune (anomalyco/rune)

USO:
    kawarimi-cam [OPCIONES DE LA APP] [OPCIONES DE HERRAMIENTAS DE RUNE]

OPCIONES DE LA APP:
    --demo                 Usa el video de demostración animado en lugar de la cámara web
    --camera <INDEX>       Índice de la cámara web que se abrirá (predeterminado: 0)
    --analyze <IMAGE>...   Ejecuta la detección de manos y sellos sobre archivos de imagen e imprime JSON
    --probe-image <IMAGE>  Renderiza el efecto de sustitución sobre una imagen fija
        --out <PNG>        Ruta de salida para --probe-image (predeterminado: kawarimi-probe.png)
        --t <SECONDS>      Instante del efecto para --probe-image (predeterminado: 0.58)
    --capture <DIR>        Ejecuta el flujo real de cámara sin interfaz durante N segundos
                           (activa el efecto automáticamente a los 2.6 s) y guarda PNG e informe
        --seconds <N>      Duración de la captura para --capture (predeterminado: 6.0)
    -h, --help             Muestra esta ayuda

TECLAS (ventana):
    Space                  Activa el efecto de sustitución ahora
    C                      Invoca clones de sombra ahora
    R                      Recaptura la placa de fondo (cuenta atrás de 3 s)
    H                      Muestra u oculta la superposición del esqueleto de la mano
    M                      Activa o desactiva el espejo de la cámara
    ,                      Abre o cierra el menú de ajustes (incluye Cámara virtual para reuniones)
    Esc                    Abre o cierra el menú de ajustes

OPCIONES SIN INTERFAZ DE RUNE (compilaciones de depuración):
    --scene <live|seal|kawarimi|setup|clones>
    --snap <PNG> [--at <SECONDS>] [--scale <N>] [--tree <JSON>] [--list-scenes]
";

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut demo = false;
    let mut camera_index = 0u32;
    let mut capture_dir: Option<String> = None;
    let mut capture_seconds = 6.0f32;
    let mut passthrough: Vec<String> = Vec::new();

    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return;
            }
            "--demo" => demo = true,
            "--capture" => {
                let Some(dir) = raw.get(i + 1).cloned() else {
                    eprintln!("--capture necesita un directorio de salida");
                    std::process::exit(2);
                };
                i += 1;
                capture_dir = Some(dir);
            }
            "--seconds" => {
                i += 1;
                if let Some(v) = raw.get(i) {
                    capture_seconds = v.parse().unwrap_or(6.0);
                }
            }
            "--camera" => {
                i += 1;
                if let Some(v) = raw.get(i) {
                    match v.parse::<u32>() {
                        Ok(n) => camera_index = n,
                        Err(_) => {
                            eprintln!("--camera espera un índice, se recibió {v:?}");
                            std::process::exit(2);
                        }
                    }
                }
            }
            "--analyze" => {
                let mut paths = Vec::new();
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                    paths.push(raw[i].clone());
                }
                if paths.is_empty() {
                    eprintln!("--analyze necesita al menos una ruta de imagen");
                    std::process::exit(2);
                }
                std::process::exit(run_analyze(&paths));
            }
            "--probe-image" => {
                let Some(path) = raw.get(i + 1).cloned() else {
                    eprintln!("--probe-image necesita una ruta de imagen");
                    std::process::exit(2);
                };
                i += 1;
                let mut out = "kawarimi-probe.png".to_string();
                let mut t = 0.58f32;
                let mut j = i + 1;
                while j < raw.len() {
                    match raw[j].as_str() {
                        "--out" if j + 1 < raw.len() => {
                            out = raw[j + 1].clone();
                            j += 2;
                        }
                        "--t" if j + 1 < raw.len() => {
                            t = raw[j + 1].parse().unwrap_or(0.58);
                            j += 2;
                        }
                        _ => break,
                    }
                }
                let _ = j;
                std::process::exit(run_probe_image(&path, &out, t));
            }
            other => passthrough.push(other.to_string()),
        }
        i += 1;
    }

    if let Some(dir) = capture_dir {
        std::process::exit(run_capture(&dir, camera_index, demo, capture_seconds));
    }

    let headless = is_headless(&passthrough);

    // Load persisted preferences before creating State/Controls so they apply from the first frame.
    let settings = Settings::load();
    let mut custom_fitted: Option<Vec<u8>> = None;
    let mut custom_pixels: Option<Pixels> = None;
    let mut custom_error: Option<String> = None;
    if let Some(path) = settings.custom_image.as_deref() {
        match custom_image::load_fitted(std::path::Path::new(path)) {
            Ok((fitted, pixels)) => {
                custom_fitted = Some(fitted);
                custom_pixels = Some(pixels);
            }
            Err(e) => {
                custom_error = Some(i18n::custom_image_load_failed(settings.language, &e));
            }
        }
    }
    let controls = Arc::new(Controls::new(&settings));
    if let Some(fitted) = &custom_fitted {
        controls.set_custom_sprite(Some(fitted.clone()));
    }
    let mut kind_pixels: Vec<Pixels> = SubstitutionKind::ALL
        .iter()
        .map(|kind| {
            let sprite = SubstitutionSprite::build_kind(*kind);
            Pixels::from_rgba(sprite.width, sprite.height, sprite.to_rgba8())
        })
        .collect();
    if let Some(pixels) = custom_pixels {
        kind_pixels[SubstitutionKind::Custom.index() as usize] = pixels;
    }
    let surface = NativeSurface::new();
    let controls_for_init = controls.clone();

    let scenes_list: &'static [(&'static str, fn(&mut State))] = &[
        ("live", |s| apply_scene(s, SceneKind::Live)),
        ("seal", |s| apply_scene(s, SceneKind::Seal)),
        ("kawarimi", |s| apply_scene(s, SceneKind::Kawarimi)),
        ("setup", |s| apply_scene(s, SceneKind::Setup)),
        ("clones", |s| apply_scene(s, SceneKind::Clones)),
    ];

    let mut spec = AppSpec::<State> {
        title: "Kawarimi Cam",
        size: (ui::WIN_W, ui::WIN_H),
        min_size: Some((ui::WIN_W, ui::WIN_H)),
        init: || unreachable!(),
        view: ui::view,
        scenes: scenes_list,
        fonts: &[],
        families: ("Inter", "ui-monospace"),
        setup: Some(setup),
        poll: None,
        on_key: Some(on_key),
    };
    spec.setup = Some(setup);

    let mut opts = WindowOptions::default();
    opts.resizable = false;
    opts.min_size = Some((ui::WIN_W, ui::WIN_H));

    let app = App::new(spec).window_options(opts).args(passthrough);
    let handle = app.handle();
    let surface_for_init = surface.clone();

    app.init(move || State {
        handle: handle.clone(),
        surface: surface_for_init,
        controls: controls_for_init,
        hud: Hud { source: if demo { "Demo feed".into() } else { format!("Camera {camera_index}") }, demo, ..Hud::default() },
        settings,
        settings_open: false,
        kind_pixels,
        custom_fitted,
        custom_error,
        plate_thumb: Pixels::new(),
        plate_thumb_serial: 0,
        vcam_setup: Arc::new(std::sync::Mutex::new(VcamSetup::default())),
        scene: None,
        demo_mode: demo,
        camera_index,
        headless,
    })
    .run();
}

fn is_headless(args: &[String]) -> bool {
    const FLAGS: [&str; 12] = [
        "--snap", "--tree", "--tree-at", "--list-scenes", "--script", "--frames", "--strip", "--trace", "--first-pixels", "--video", "--html", "--desktop",
    ];
    args.iter().any(|a| FLAGS.contains(&a.as_str()))
}

fn apply_scene(s: &mut State, kind: SceneKind) {
    s.scene = Some(kind);
    s.settings_open = false;
    s.hud = scenes::hud_for_scene(kind);
    s.settings.show_skeleton = true;
    s.settings.mirror = false;
    s.settings.sensitivity = Sensitivity::Normal;
    s.controls.show_skeleton.store(true, Ordering::Relaxed);
    s.controls.mirror.store(false, Ordering::Relaxed);
    s.controls.sensitivity.store(Sensitivity::Normal.index(), Ordering::Relaxed);
}

fn setup(s: &mut State, waker: rune::Waker) {
    let is_static = s.headless || s.scene.is_some();
    if is_static {
        s.surface.set_waker(waker);
        let kind = s.scene.unwrap_or(SceneKind::Live);
        let frame = scenes::demo_scene_frame(kind, s.settings.substitution_kind, s.custom_fitted.as_deref());
        push_frame(&s.surface, &frame, 1);
        if s.hud.plate_locked {
            s.plate_thumb = Pixels::from_rgba(160, 120, scenes::demo_plate_thumb());
            s.plate_thumb_serial = s.hud.plate_serial.max(1);
        }
        return;
    }
    let cfg = WorkerConfig { demo: s.demo_mode, camera_index: s.camera_index };
    worker::spawn_worker(s.handle.clone(), s.surface.clone(), s.controls.clone(), cfg, waker);
}

fn push_frame(surface: &NativeSurface, frame: &RgbFrame, serial: u64) {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    let bytes = ByteFrame {
        width: frame.width as u32,
        height: frame.height as u32,
        format: Format::Bgra,
        color: ColorInfo::default(),
        planes: [bgra, Vec::new()],
    };
    let _ = surface.push_bytes(bytes, serial);
}

fn on_key(s: &mut State, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if s.headless || s.scene.is_some() {
        return false;
    }
    // The settings modal is a light keyboard mode: `,` toggles it and Esc opens or closes it.
    if let Key::Text(t) = &ev.key {
        if t == "," {
            s.settings_open = !s.settings_open;
            return true;
        }
    }
    if matches!(&ev.key, Key::Escape) {
        s.settings_open = !s.settings_open;
        return true;
    }
    if s.settings_open {
        return true;
    }
    if s.hud.cam_error.is_some() && s.hud.model_error.is_some() {
        return false;
    }
    match &ev.key {
        Key::Text(t) if t == " " => {
            s.controls.trigger.store(true, Ordering::Relaxed);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("c") => {
            s.controls.trigger_clones.store(true, Ordering::Relaxed);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("r") => {
            if !s.hud.demo {
                s.controls.recapture.store(true, Ordering::Relaxed);
            }
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("h") => {
            s.settings.show_skeleton = !s.settings.show_skeleton;
            s.controls.show_skeleton.store(s.settings.show_skeleton, Ordering::Relaxed);
            s.persist_settings();
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("m") => {
            s.settings.mirror = !s.settings.mirror;
            s.controls.mirror.store(s.settings.mirror, Ordering::Relaxed);
            s.persist_settings();
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// CLI tool modes (model verification without the UI)
// ---------------------------------------------------------------------------------------------

fn round4(v: f32) -> f32 {
    (v * 10000.0).round() / 10000.0
}

fn run_analyze(paths: &[String]) -> i32 {
    let mut det = match HandLandmarker::new(4) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error del modelo: {e}");
            return 1;
        }
    };
    let mut failed = false;
    for path in paths {
        let img = match image::open(path) {
            Ok(i) => i.to_rgb8(),
            Err(e) => {
                eprintln!("{path}: {e}");
                failed = true;
                continue;
            }
        };
        let (w, h) = (img.width() as usize, img.height() as usize);
        let frame = RgbFrame { width: w, height: h, data: img.into_raw() };
        let t = Instant::now();
        let hands = det.detect(&frame, 2).unwrap_or_default();
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let aspect = w as f32 / h as f32;
        let hands_json: Vec<serde_json::Value> = hands
            .iter()
            .enumerate()
            .map(|(idx, hand)| {
                let f = seal_features(hand, aspect);
                serde_json::json!({
                    "index": idx,
                    "score": round4(hand.score),
                    "handedness": round4(hand.handedness),
                    "seal_score": round4(f.score),
                    "seal": {
                        "index_extended": round4(f.index_extended),
                        "middle_extended": round4(f.middle_extended),
                        "ring_curled": round4(f.ring_curled),
                        "pinky_curled": round4(f.pinky_curled),
                        "joined": round4(f.joined),
                        "tip_gap": round4(f.tip_gap),
                        "dip_gap": round4(f.dip_gap),
                    },
                    "wrist": [round4(hand.landmarks[0].x), round4(hand.landmarks[0].y)],
                    "landmarks": hand.landmarks.iter().map(|l| [round4(l.x), round4(l.y)]).collect::<Vec<_>>(),
                })
            })
            .collect();
        let obj = serde_json::json!({
            "image": path,
            "width": w,
            "height": h,
            "inference_ms": round4(ms),
            "hand_count": hands_json.len(),
            "hands": hands_json,
        });
        println!("{}", serde_json::to_string(&obj).unwrap_or_default());
    }
    if failed { 1 } else { 0 }
}


/// Real-camera, UI-less verification run: feeds the full `JutsuEngine` pipeline from the webcam,
/// auto-triggers the substitution effect at 2.6 s and saves PNG stills + a JSON summary.
fn run_capture(dir: &str, camera_index: u32, demo: bool, seconds: f32) -> i32 {
    use kawarimi_core::demo_runtime::DemoRuntime;
    use kawarimi_core::engine::ProcessOptions;

    let out_dir = std::path::Path::new(dir);
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        eprintln!("{}: {e}", out_dir.display());
        return 1;
    }
    let save = |name: &str, frame: &RgbFrame| -> Option<String> {
        let path = out_dir.join(name);
        let img = image::RgbImage::from_raw(frame.width as u32, frame.height as u32, frame.data.clone())?;
        match img.save(&path) {
            Ok(()) => Some(path.display().to_string()),
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                None
            }
        }
    };
    let mut saved: Vec<String> = Vec::new();

    if demo {
        let mut rt = DemoRuntime::new();
        let start = Instant::now();
        let mut last = Instant::now();
        let mut frames = 0u32;
        let mut took_trigger = false;
        let mut took_effect = false;
        while start.elapsed().as_secs_f32() < seconds.min(12.0) {
            let now = Instant::now();
            let dt = (now - last).as_secs_f32().clamp(0.001, 0.08);
            last = now;
            let out = rt.tick(dt);
            frames += 1;
            if out.triggered && !took_trigger {
                took_trigger = true;
                saved.extend(save("demo_01_seal.png", &out.frame));
            }
            if out.effect_active && out.effect_t >= 0.5 && !took_effect {
                took_effect = true;
                saved.extend(save("demo_02_kawarimi.png", &out.frame));
            }
            if took_effect && out.effect_t > 0.5 && out.effect_active && !saved.iter().any(|p| p.ends_with("demo_03_hold.png")) && out.effect_t >= 1.1 {
                saved.extend(save("demo_03_hold.png", &out.frame));
            }
            let sleep = std::time::Duration::from_millis(30).saturating_sub(now.elapsed());
            if !sleep.is_zero() {
                std::thread::sleep(sleep);
            }
        }
        println!("{}", serde_json::json!({"mode": "demo", "frames": frames, "saved": saved}));
        return 0;
    }

    let mut cam = match CameraFeed::open(camera_index) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error de cámara: {e}");
            return 1;
        }
    };
    println!("cámara {}x{} abierta", cam.width, cam.height);
    let mut engine = match JutsuEngine::new(2, 4, cam.width as usize, cam.height as usize) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error del motor: {e}");
            return 1;
        }
    };
    let opts = ProcessOptions {
        mirror: false,
        show_skeleton: true,
        sensitivity: Sensitivity::Normal,
        substitution_kind: SubstitutionKind::Log,
        max_hands: 2,
        custom_sprite: None,
    };
    let start = Instant::now();
    let mut last = start;
    let mut last_log = start;
    let mut frames = 0u32;
    let mut trigger_requested = false;
    let mut trigger_at_saved = false;
    let mut effect_events = 0u32;
    let mut flash_saved = false;
    let mut mid_saved = false;
    let mut hold_saved = false;
    let mut fade_saved = false;
    let mut after_saved = false;
    let mut fps_ema = 0.0f32;
    let mut peak_fps = 0.0f32;

    loop {
        let elapsed = start.elapsed().as_secs_f32();
        if elapsed > seconds {
            break;
        }
        let frame = match cam.next_frame() {
            Ok(f) => f,
            Err(e) => {
                eprintln!("error de fotograma de cámara: {e}");
                break;
            }
        };
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().clamp(0.001, 0.25);
        last = now;
        fps_ema += (dt.recip().clamp(1.0, 90.0) - fps_ema) * 0.08;
        if elapsed > 1.0 {
            peak_fps = peak_fps.max(fps_ema);
        }
        if !trigger_requested && elapsed >= 2.6 {
            trigger_requested = true;
            engine.request_trigger();
        }
        let out = engine.process(frame, dt, &opts);
        frames += 1;
        if out.triggered {
            effect_events += 1;
        }
        if elapsed >= 2.0 && !out.effect_active && !trigger_at_saved && !trigger_requested {
            trigger_at_saved = true;
            saved.extend(save("01_live.png", &out.frame));
        }
        if out.effect_active {
            if !flash_saved && out.effect_t >= 0.04 {
                flash_saved = true;
                saved.extend(save("02_flash.png", &out.frame));
            }
            if !mid_saved && out.effect_t >= 0.45 {
                mid_saved = true;
                saved.extend(save("03_kawarimi.png", &out.frame));
            }
            if !hold_saved && out.effect_t >= 1.2 {
                hold_saved = true;
                saved.extend(save("04_hold.png", &out.frame));
            }
            if !fade_saved && out.effect_t >= 2.2 {
                fade_saved = true;
                saved.extend(save("05_fade.png", &out.frame));
            }
        } else if trigger_requested && !after_saved && flash_saved {
            after_saved = true;
            saved.extend(save("06_after.png", &out.frame));
        }
        if now.duration_since(last_log).as_millis() >= 600 {
            last_log = now;
            let plate = match engine.background().plate() {
                Some(p) => format!("locked clean={} cov={:.2}", p.clean, p.coverage),
                None => format!("unlocked cov={:.2}", out.plate_coverage),
            };
            println!(
                "t={elapsed:4.1}s fps={fps_ema:4.1} hands={} seal={:.2} eff={} t={:.2} plate=[{plate}] matte_cov={:.2} hands_ms={:.1} seg_ms={:.0}",
                out.hands_seen, out.seal.score, out.effect_active, out.effect_t, out.coverage, out.hands_ms, out.seg_ms
            );
            if out.triggered {
                println!("  -> sustitución activada (sello de mano o solicitud manual)");
            }
        }
    }
    let plate = engine.background().plate().map(|p| serde_json::json!({"clean": p.clean, "coverage": round4(p.coverage), "locked": true}));
    let summary = serde_json::json!({
        "mode": "camera",
        "camera": camera_index,
        "frames": frames,
        "seconds": round4(seconds),
        "avg_fps_last": round4(fps_ema),
        "peak_fps": round4(peak_fps),
        "effect_events": effect_events,
        "plate": plate,
        "saved": saved,
    });
    println!("{}", serde_json::to_string(&summary).unwrap_or_default());
    0
}

fn run_probe_image(path: &str, out_path: &str, t: f32) -> i32 {
    let img = match image::open(path) {
        Ok(i) => i.to_rgb8(),
        Err(e) => {
            eprintln!("{path}: {e}");
            return 1;
        }
    };
    let (w, h) = (img.width() as usize, img.height() as usize);
    let frame = RgbFrame { width: w, height: h, data: img.into_raw() };
    let mut engine = match JutsuEngine::new(4, 4, w, h) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error del motor: {e}");
            return 1;
        }
    };
    match probe_image_effect(&mut engine, &frame, t, 42) {
        Ok((out, mask, anchor)) => {
            let rgb = match image::RgbImage::from_raw(out.width as u32, out.height as u32, out.data.clone()) {
                Some(i) => i,
                None => {
                    eprintln!("tamaño de fotograma no válido");
                    return 1;
                }
            };
            if let Err(e) = rgb.save(out_path) {
                eprintln!("{out_path}: {e}");
                return 1;
            }
            let bb = mask.bbox(0.5);
            let summary = serde_json::json!({
                "image": path,
                "out": out_path,
                "t": t,
                "size": [w, h],
                "matte_coverage": round4(mask.coverage(0.5)),
                "person_bbox": bb.map(|b| [b.x0, b.y0, b.x1, b.y1]),
                "log_anchor": [round4(anchor[0]), round4(anchor[1])],
            });
            println!("{}", serde_json::to_string(&summary).unwrap_or_default());
            0
        }
        Err(e) => {
            eprintln!("error de sonda: {e}");
            1
        }
    }
}

// Keep the AppHandle import used in signatures/docs.
#[allow(dead_code)]
fn _handle_type(_: AppHandle<State>) {}
