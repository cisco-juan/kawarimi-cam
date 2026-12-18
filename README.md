# Kawarimi Cam

Camera effects app built with [Rune](https://github.com/anomalyco/rune), the native Rust UI
framework from the creators of OpenCode.

v0.1 ships **one effect: the Substitution Jutsu (変わり身の術)**.

> Make a seal with your hand — index and middle fingers extended and pressed together, ring and
> pinky curled — and hold it for ~0.35 s. A poof of smoke, a flash and a shockwave later, you are
> gone: a wooden log stands in your place and the camera shows only the room behind you.

Everything runs on-device: camera capture, MediaPipe hand landmarks, MODNet person matting, the
seal recognizer, the background plate and the compositor are native Rust + ONNX Runtime. No cloud,
no browser, no Electron.

![Kawarimi scene](screenshots/kawarimi.png)

## Run

```bash
cd kawarimi-cam
cargo run -p kawarimi-cam             # live webcam (first camera, 640x480 @ 30 fps)
cargo run -p kawarimi-cam -- --demo   # animated demo feed, no webcam needed
```

On this machine Rune is already compiled in `~/pc-agent/desktop/target`, so the fastest way to
build is `./scripts/run.sh` (it reuses that target directory when present). A standalone first
build from `crates.io` + the local Rune checkout takes a few minutes.

The app links against the local Rune checkout at `~/pc-agent/rune-upstream` (path dependency)
and its vendored forks (`../../pc-agent/rune-upstream/vendor/*` in the workspace `Cargo.toml`).
To pin upstream instead, replace those paths with
`rune = { git = "https://github.com/anomalyco/rune", rev = "<dev rev>" }` and copy the
`[patch.crates-io]` table from that revision.

### Keys

| Key | Action |
| --- | --- |
| `Space` | Trigger the substitution effect now |
| `R` | Recapture the background plate (3 s countdown: step out of frame) |
| `H` | Toggle the hand skeleton overlay |
| `M` | Toggle camera mirroring |

The sidebar exposes the same controls plus a seal sensitivity segmented control
(Easy / Normal / Strict).

## How the effect works

1. **Hand landmarks** — `models/palm_detection_full_Nx3x192x192.onnx` finds palms (SSD decode +
   MediaPipe weighted NMS), `models/hand_landmark_full_Nx3x224x224.onnx` regresses 21 keypoints
   per hand. The Rust port matches the reference Python pipeline 1:1 (same scores on the
   MediaPipe test photos).
2. **Seal recognizer** (`crates/kawarimi-core/src/gesture.rs`) — per hand it scores:
   index + middle extended, ring + pinky curled, and the two extended fingers *joined*
   (small tip/DIP gaps, parallel direction). A latch tracks how long the seal is held, fires
   once at 0.35 s, and only re-arms after the hand is released. A spread victory sign or an
   open hand scores ~0.
3. **Background plate** (`background.rs`) — the effect needs the room without you. The model
   locks an empty-scene frame automatically, and when the app starts with you already in frame
   it kicks off the 3 s `Recapture background` countdown once: step out and the first empty
   frame locks as the clean plate. Until then it collects background pixels outside your
   silhouette. If no clean pixel was ever seen (countdown expired with you still in frame), the
   hole is reconstructed by a push-pull multi-scale fill blended with a robust smooth wall
   surface anchored to the real boundary colours (Poisson correction) plus matched sensor grain —
   no dark silhouette blob and no directional streaks.
4. **Person matte** (`models/modnet.onnx`, `matte.rs`) — MODNet portrait matting runs on its own
   latest-wins thread (`MatteService`) at 384 px short side (~8 Hz), so the 30 fps compositor
   never waits for it. The matte is cleaned of isolated specks, holes closed and grown a few
   pixels with a soft feather (`Mask::cover_matte`) so hair and shoulders vanish cleanly.
5. **Kawarimi compositor** (`effect.rs`, `sprites.rs`) — while the effect runs (2.45 s) the
   person is replaced by the background plate, a cel-shaded anime-style log (ink outline, flat
   light/shadow bands, growth rings, carved leaf-swirl emblem, bright leaves) pops in with a
   springy overshoot, and cel-shaded poof clouds, impact rays, leaves, sparkles, shockwave
   rings, a white flash and a short camera shake sell the substitution. At the end the log
   vanishes in a second poof and the live person fades back in. No bitmap assets are bundled:
   the log sprite and all effects are drawn from signed-distance shapes at startup.
6. **Rune UI** (`crates/kawarimi-app/src/ui.rs`) — `NativeSurface` shows composited BGRA frames
   pushed by the worker thread; the sidebar shows the active effect, the clean background
   plate (thumbnail + coverage), and controls.

## Headless scenes (Rune tooling)

Debug builds include Rune's headless CLI:

```bash
cargo run -p kawarimi-cam -- --list-scenes
# live, seal, kawarimi, setup

cargo run -p kawarimi-cam -- --scene seal --snap /tmp/seal.png --scale 2
cargo run -p kawarimi-cam -- --scene kawarimi --snap /tmp/kawarimi.png --scale 2
```

| Scene | Shows |
| --- | --- |
| `live` | open hand, cyan skeleton, clean plate locked, armed effect |
| `seal` | joined two-finger seal, amber skeleton, 68% hold ring and meter |
| `kawarimi` | effect at t = 0.58 s: person replaced by the room, cel log + poof clouds + leaves |
| `setup` | recapture countdown overlay ("step out of frame") before a plate is locked |

The frames come from a deterministic procedural demo scene (`crates/kawarimi-core/src/demo.rs`)
composed through the real gesture scorer and compositor.

## CLI tools

```bash
# Hand landmarks + seal features on photos (JSON per image)
cargo run -p kawarimi-cam -- --analyze fixtures/victory.jpg fixtures/woman_hands.jpg

# Full matting + effect on a still image (prints matte/bbox/anchor summary, writes PNG)
cargo run -p kawarimi-cam -- --probe-image fixtures/woman_hands.jpg --out /tmp/probe.png --t 0.58

# UI-less real camera run: full pipeline for 6 s, auto-triggers at 2.6 s, saves stills + stats
cargo run -p kawarimi-cam -- --capture /tmp/kawarimi-capture --seconds 6
```

`--capture` is the quickest way to check the real webcam pipeline without a display: it prints
per-600 ms stats (fps, hands, seal score, effect time, plate state, matte coverage, inference
times) and writes `01_live.png`, `02_flash.png`, `03_kawarimi.png`, `04_hold.png`,
`05_fade.png` and `06_after.png` plus a JSON summary line.

Tuning knob (environment variable): `KAWARIMI_SEG_SIDE` (MODNet short side, default 384).
On the development machine the threaded pipeline runs at a steady ~30-35 fps (hands ~7-12 ms
per frame on the main loop; MODNet ~110-130 ms per pass on its own thread, ~8 fresh mattes
per second).

## Tests

```bash
cargo test -p kawarimi-core        # unit + real-model integration tests (~1 s, no Rune build)
cargo check -p kawarimi-cam        # compile the Rune app (reuses the shared target via scripts/run.sh)
```

Covered:

- `gesture`: synthetic seal / victory / open / pointing hands, aspect + scale invariance,
  hold → single trigger, brief flicker tolerance, release re-arm.
- `background`: auto-lock on empty frames, busy scenes never lock, partial plate on countdown
  expiry, history reuse across frames, inpainted gradient + grain, frozen locked plate.
- `frame`: `cover_matte` removes isolated specks, closes holes and grows the silhouette.
- `effect`: timeline (cover / log alpha / scale), mask-anchored log placement, compositor
  removes the person and reveals the plate, restores the live frame afterwards, log-only
  fallback without a plate, flash/shake decay.
- `sprites`: procedural cel-shaded log sprite sanity (opaque warm body, dark ink outline,
  bright highlight band, transparent corners, light cut face).
- `demo`: demo seal hand scores as a seal, open demo hand does not, room frame/matte sanity.
- `tests/models.rs`: real ONNX inference on the MediaPipe fixture photos (1/1/1/2 hands,
  victory sign rejected vs demo seal accepted, MODNet matte coverage and determinism).
- `--analyze` printout on `fixtures/victory.jpg` (seal score 0.00), `fixtures/woman_hands.jpg`
  (2 hands, both 0.00) and the synthetic seal (1.00).

## Project layout

```
kawarimi-cam/
├── Cargo.toml                     workspace (core + app) + Rune vendor patches
├── models/                        embedded ONNX weights + licenses
├── fixtures/                      MediaPipe test photos for tests / --analyze
├── screenshots/                   rendered headless scenes
├── scripts/                       run.sh / snap.sh helpers
└── crates/
    ├── kawarimi-core/             no UI dependencies (fast to test)
    │   ├── src/frame.rs           RGB frames, soft mattes, bbox, blur, resize
    │   ├── src/draw.rs            premultiplied Canvas + SDF primitives, noise
    │   ├── src/hand.rs            landmarks, connections
    │   ├── src/models.rs          ORT hand pipeline (palm + landmark) & MODNet
    │   ├── src/matte.rs           latest-wins MODNet matte thread
    │   ├── src/gesture.rs         two-finger seal score + latch tracker
    │   ├── src/background.rs      clean plate capture + push-pull/surface inpainting
    │   ├── src/effect.rs          substitution timeline, particles, compositor, overlays
    │   ├── src/sprites.rs         procedural substitution-log sprite
    │   ├── src/camera.rs          nokhwa webcam feed
    │   ├── src/demo.rs            procedural room + ninja + demo hand
    │   ├── src/demo_runtime.rs    animated --demo feed
    │   ├── src/engine.rs          per-frame pipeline (hands → matte → seal → effect)
    │   └── examples/              hand_probe, cam_probe, scene_probe, dump_sprites
    └── kawarimi-app/              Rune desktop app
        ├── src/main.rs            CLI, app wiring, --analyze, --probe-image
        ├── src/state.rs           UI state, HUD snapshot, lock-free controls
        ├── src/scenes.rs          headless scene frames + HUD
        ├── src/worker.rs          camera/demo worker → NativeSurface + HUD
        └── src/ui.rs              Rune view (stage, HUD, sidebar)
```

## Notes & limitations

- The clean plate is only as good as the frame it captured: if you are in frame when the
  countdown expires, the missing part is blur-filled instead of cleanly reconstructed.
- Hand landmarks need a reasonably lit, unoccluded hand; the sensitivity control trades
  false positives for strictness.
- v0.1 deliberately ships a single effect (substitution). The pipeline is split into
  `gesture` → `effect` modules so more seals/effects can be added without touching the camera
  or UI plumbing.
- Linux build needs `libxkbcommon0` and `libwayland-client0` at runtime (Rune requirement).
- See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for model, fixture and library licenses.
