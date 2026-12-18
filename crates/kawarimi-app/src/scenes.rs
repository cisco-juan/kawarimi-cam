//! Deterministic demo frames + HUD values for the headless Rune scenes (`live`, `seal`,
//! `kawarimi`, `setup`, `clones`) and the plate thumbnail helper.

use kawarimi_core::demo::{demo_hand, DemoKit, DEMO_H, DEMO_W};
use kawarimi_core::effect::{Compositor, ComposeInput, KawarimiEffect};
use kawarimi_core::frame::RgbFrame;
use kawarimi_core::gesture::{seal_features, SealUpdate};
use kawarimi_core::sprites::{SubstitutionKind, SubstitutionSprite};

use crate::state::{Hud, SceneKind};

/// Compose the demo frame for `kind` (640x480) using the real compositor.
pub fn demo_scene_frame(kind: SceneKind, substitution: SubstitutionKind, custom_fitted: Option<&[u8]>) -> RgbFrame {
    let kit = DemoKit::new();
    let mut comp = Compositor::new();
    if let Some(bytes) = custom_fitted {
        if let Some(sprite) = SubstitutionSprite::from_canvas_rgba(384, 384, bytes) {
            comp.set_custom_sprite(Some(sprite));
        }
    }
    let mut out = RgbFrame::new(DEMO_W, DEMO_H);
    let fx_idle = KawarimiEffect::new();
    match kind {
        SceneKind::Live => {
            let hand = demo_hand(false);
            let (frame, mask) = kit.frame(Some(&hand));
            let seal = SealUpdate { score: 0.03, raw_score: 0.01, progress: 0.0, sealing: false, triggered: false, hand: None, per_hand: vec![0.01] };
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand], seal: Some(&seal), clone_seal: None, plate: Some(&kit.plate), fx: &fx_idle };
            comp.compose(&input, &mut out);
            out
        }
        SceneKind::Seal => {
            let hand = demo_hand(true);
            let (frame, mask) = kit.frame(Some(&hand));
            let f = seal_features(&hand, DEMO_W as f32 / DEMO_H as f32);
            let seal = SealUpdate { score: f.score, raw_score: f.score, progress: 0.68, sealing: true, triggered: false, hand: Some(0), per_hand: vec![f.score] };
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand], seal: Some(&seal), clone_seal: None, plate: Some(&kit.plate), fx: &fx_idle };
            comp.compose(&input, &mut out);
            out
        }
        SceneKind::Kawarimi => {
            let hand = demo_hand(true);
            let (frame, mask) = kit.frame(Some(&hand));
            let mut fx = KawarimiEffect::new().with_kind(substitution);
            fx.trigger_for_mask(&mask, 42);
            fx.t = 0.58;
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&kit.plate), fx: &fx };
            comp.compose(&input, &mut out);
            out
        }
        SceneKind::Setup => {
            let hand = demo_hand(false);
            let (frame, mask) = kit.frame(Some(&hand));
            let seal = SealUpdate { score: 0.02, raw_score: 0.01, progress: 0.0, sealing: false, triggered: false, hand: None, per_hand: vec![0.01] };
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand], seal: Some(&seal), clone_seal: None, plate: Some(&kit.plate), fx: &fx_idle };
            comp.compose(&input, &mut out);
            out
        }
        SceneKind::Clones => {
            let hand = demo_hand(true);
            let (frame, mask) = kit.frame(Some(&hand));
            let mut fx = KawarimiEffect::new();
            fx.trigger_clones(&mask, 42);
            fx.t = 2.3;
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&kit.plate), fx: &fx };
            comp.compose(&input, &mut out);
            out
        }
    }
}

/// A 160x120 RGBA thumbnail from a full frame (used for the plate preview).
pub fn thumbnail_rgba(frame: &RgbFrame, w: usize, h: usize) -> Vec<u8> {
    let small = frame.resize(w, h);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for px in small.data.chunks_exact(3) {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    rgba
}

/// Demo plate thumbnail (the room without the ninja).
pub fn demo_plate_thumb() -> Vec<u8> {
    let kit = DemoKit::new();
    thumbnail_rgba(&kit.plate, 160, 120)
}

pub fn hud_for_scene(kind: SceneKind) -> Hud {
    let mut hud = Hud { source: "Demo feed".into(), camera_label: "640×480".into(), demo: true, fps: 30.0, plate_locked: true, plate_clean: true, plate_coverage: 1.0, coverage: 0.31, plate_serial: 1, ..Hud::default() };
    match kind {
        SceneKind::Live => {
            hud.hands = 1;
            hud.seal_score = 0.03;
        }
        SceneKind::Seal => {
            hud.hands = 1;
            hud.sealing = true;
            hud.seal_score = seal_features(&demo_hand(true), DEMO_W as f32 / DEMO_H as f32).score;
            hud.seal_progress = 0.68;
        }
        SceneKind::Kawarimi => {
            hud.hands = 0;
            hud.sealing = true;
            hud.seal_progress = 1.0;
            hud.seal_score = 0.98;
            hud.effect_active = true;
            hud.effect_t = 0.58;
            hud.trigger_serial = 1;
        }
        SceneKind::Setup => {
            hud.hands = 1;
            hud.seal_score = 0.02;
            hud.plate_locked = false;
            hud.plate_clean = false;
            hud.plate_coverage = 0.41;
            hud.countdown = Some(1.8);
            hud.trigger_serial = 0;
            hud.plate_serial = 0;
        }
        SceneKind::Clones => {
            hud.hands = 0;
            hud.sealing = false;
            hud.seal_progress = 0.0;
            hud.seal_score = 0.0;
            hud.clone_sealing = false;
            hud.clone_progress = 1.0;
            hud.clone_score = 0.98;
            hud.effect_active = true;
            hud.effect_clones = true;
            hud.effect_t = 2.3;
            hud.trigger_serial = 1;
        }
    }
    hud
}
