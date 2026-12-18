//! Animated `--demo` feed: the demo ninja raises an open hand, seals, casts the substitution
//! effect, holds the latch while the seal is kept, releases, and loops. It drives the same seal
//! tracker, effect and compositor as the camera pipeline.

use std::sync::Arc;

use crate::demo::{demo_hand, DemoKit, DEMO_H, DEMO_W};
use crate::effect::{Compositor, ComposeInput, KawarimiEffect};
use crate::frame::RgbFrame;
use crate::gesture::{CloneSealUpdate, SealTracker, SealUpdate};
use crate::hand::Hand;
use crate::sprites::{SubstitutionKind, SubstitutionSprite};

pub struct DemoOutput {
    pub frame: RgbFrame,
    pub hands: Vec<Hand>,
    pub seal: SealUpdate,
    /// Demo clone-seal tracker output (the demo only shows one hand, so this stays default).
    pub clone_seal: CloneSealUpdate,
    pub effect_active: bool,
    /// True while the active demo effect is the shadow-clones timeline.
    pub effect_clones: bool,
    pub effect_t: f32,
    pub triggered: bool,
    pub plate_ok: bool,
    pub countdown: Option<f32>,
}

pub struct DemoRuntime {
    kit: DemoKit,
    compositor: Compositor,
    tracker: SealTracker,
    fx: KawarimiEffect,
    fx_plate: Option<RgbFrame>,
    timer: f32,
    seed: u32,
    countdown: Option<f32>,
    custom_upload: Option<Arc<Vec<u8>>>,
    clone_trigger_pending: bool,
}

fn sealed_hud_seal() -> SealUpdate {
    SealUpdate { score: 0.97, raw_score: 0.99, progress: 1.0, sealing: true, triggered: false, hand: Some(0), per_hand: vec![0.99] }
}

impl DemoRuntime {
    pub fn new() -> Self {
        Self {
            kit: DemoKit::new(),
            compositor: Compositor::new(),
            tracker: SealTracker::default(),
            fx: KawarimiEffect::new(),
            fx_plate: None,
            timer: 0.0,
            seed: 7,
            countdown: None,
            custom_upload: None,
            clone_trigger_pending: false,
        }
    }

    pub fn show_skeleton(&mut self, on: bool) {
        self.compositor.show_skeleton = on;
    }

    pub fn set_kind(&mut self, kind: SubstitutionKind) {
        self.fx.set_kind(kind);
    }

    /// Upload (or clear) the fitted 384x384 RGBA8 custom sprite. Rebuilds only when the buffer
    /// pointer changes.
    pub fn set_custom_sprite(&mut self, bytes: Option<Arc<Vec<u8>>>) {
        let unchanged = match (&self.custom_upload, &bytes) {
            (None, None) => true,
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            _ => false,
        };
        if unchanged {
            return;
        }
        let sprite = bytes.as_ref().and_then(|upload| SubstitutionSprite::from_canvas_rgba(384, 384, upload.as_slice()));
        self.compositor.set_custom_sprite(sprite);
        self.custom_upload = bytes;
    }

    pub fn trigger_now(&mut self) {
        self.countdown = None;
        self.timer = 1.4;
    }

    /// Request an immediate shadow-clones trigger on the next tick.
    pub fn trigger_clones_now(&mut self) {
        self.countdown = None;
        self.timer = 0.0;
        self.clone_trigger_pending = true;
    }

    /// Start the 3-second "step out of frame" recapture countdown in the demo feed too.
    pub fn begin_recapture(&mut self) {
        self.countdown = Some(3.0);
    }

    pub fn tick(&mut self, dt: f32) -> DemoOutput {
        let dt = dt.clamp(0.0, 0.1);
        let aspect = DEMO_W as f32 / DEMO_H as f32;
        if let Some(t) = self.countdown.as_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.countdown = None;
            }
            self.timer = 0.0;
        }
        let countdown = self.countdown;

        if self.clone_trigger_pending {
            self.clone_trigger_pending = false;
            let seal_hand = demo_hand(true);
            let (frame, mask) = self.kit.frame(Some(&seal_hand));
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.fx.trigger_clones(&mask, self.seed);
            self.fx_plate = Some(self.kit.plate.clone());
            let mut out = RgbFrame::new(DEMO_W, DEMO_H);
            let input = ComposeInput {
                frame: &frame,
                mask: Some(&mask),
                hands: &[],
                seal: None,
                clone_seal: None,
                plate: self.fx_plate.as_ref(),
                fx: &self.fx,
            };
            self.compositor.compose(&input, &mut out);
            return DemoOutput {
                frame: out,
                hands: vec![],
                seal: sealed_hud_seal(),
                clone_seal: CloneSealUpdate::default(),
                effect_active: true,
                effect_clones: true,
                effect_t: 0.0,
                triggered: true,
                plate_ok: true,
                countdown,
            };
        }

        if self.fx.active {
            self.fx.update(dt);
            // Keep feeding the seal hand so the tracker stays latched while the effect plays.
            let seal_hand = demo_hand(true);
            self.tracker.update(&[seal_hand.clone()], aspect, dt);
            let (frame, mask) = self.kit.frame(Some(&seal_hand));
            let effect_clones = self.fx.active && self.fx.is_clones();
            let mut out = RgbFrame::new(DEMO_W, DEMO_H);
            let input = ComposeInput {
                frame: &frame,
                mask: Some(&mask),
                hands: &[],
                seal: None,
                clone_seal: None,
                plate: self.fx_plate.as_ref(),
                fx: &self.fx,
            };
            self.compositor.compose(&input, &mut out);
            if !self.fx.active {
                // Effect done: reset the latch cycle.
                self.tracker.reset();
                self.fx_plate = None;
                self.timer = 0.0;
            }
            return DemoOutput {
                frame: out,
                hands: vec![],
                seal: sealed_hud_seal(),
                clone_seal: CloneSealUpdate::default(),
                effect_active: self.fx.active,
                effect_clones,
                effect_t: self.fx.t,
                triggered: false,
                plate_ok: true,
                countdown,
            };
        }

        self.timer += dt;
        let show_seal = self.timer >= 1.15;
        let hand = demo_hand(show_seal);
        let (frame, mask) = self.kit.frame(Some(&hand));
        let seal = self.tracker.update(&[hand.clone()], aspect, dt);
        if seal.triggered {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.fx.trigger_for_mask(&mask, self.seed);
            self.fx_plate = Some(self.kit.plate.clone());
            // Show the trigger frame at t = 0 with the flash starting.
            let (frame2, mask2) = self.kit.frame(Some(&hand));
            let mut out = RgbFrame::new(DEMO_W, DEMO_H);
            let input = ComposeInput {
                frame: &frame2,
                mask: Some(&mask2),
                hands: &[],
                seal: None,
                clone_seal: None,
                plate: self.fx_plate.as_ref(),
                fx: &self.fx,
            };
            self.compositor.compose(&input, &mut out);
            return DemoOutput {
                frame: out,
                hands: vec![],
                seal,
                clone_seal: CloneSealUpdate::default(),
                effect_active: true,
                effect_clones: false,
                effect_t: 0.0,
                triggered: true,
                plate_ok: true,
                countdown,
            };
        }
        // Idle / sealing frame with skeleton overlay.
        let mut out = RgbFrame::new(DEMO_W, DEMO_H);
        let input = ComposeInput {
            frame: &frame,
            mask: Some(&mask),
            hands: &[hand.clone()],
            seal: Some(&seal),
            clone_seal: None,
            plate: None,
            fx: &self.fx,
        };
        self.compositor.compose(&input, &mut out);
        DemoOutput {
            frame: out,
            hands: vec![hand],
            seal,
            clone_seal: CloneSealUpdate::default(),
            effect_active: false,
            effect_clones: false,
            effect_t: 0.0,
            triggered: false,
            plate_ok: true,
            countdown,
        }
    }
}

impl Default for DemoRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_hand;

    fn mean_abs_diff(a: &RgbFrame, b: &RgbFrame) -> f32 {
        let sum: u64 = a
            .data
            .iter()
            .zip(b.data.iter())
            .map(|(&x, &y)| (x as i32 - y as i32).unsigned_abs() as u64)
            .sum();
        sum as f32 / a.data.len() as f32
    }

    fn bright_green_pixels(frame: &RgbFrame) -> usize {
        let mut n = 0;
        for y in 0..frame.height {
            for x in 0..frame.width {
                let p = frame.get(x, y);
                if p[1] > 180 && p[0] < 90 && p[2] < 120 && p[1] as i32 - p[0] as i32 > 100 {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn trigger_clones_now_plays_clones_over_plate_and_returns_to_idle_loop() {
        let mut rt = DemoRuntime::new();
        let kit = DemoKit::new();
        let (live, _) = kit.frame(Some(&demo_hand(false)));
        let idle = rt.tick(1.0 / 30.0);
        assert!(!idle.effect_active && !idle.effect_clones);

        rt.trigger_clones_now();
        let first = rt.tick(1.0 / 30.0);
        assert!(first.effect_active, "clone trigger frame is active");
        assert!(first.effect_clones, "clone trigger frame is clone mode");
        assert!(first.triggered, "clone trigger is a one-frame edge event");
        assert_eq!(first.effect_t, 0.0);
        assert!(mean_abs_diff(&first.frame, &live) > 5.0, "clone trigger frame differs from live");

        let dt = 1.0 / 30.0;
        let mut mid_diff = 0.0f32;
        let mut finished = false;
        for i in 0..140 {
            let out = rt.tick(dt);
            if out.effect_active {
                assert!(out.effect_clones, "clone effect stays in clone mode at tick {i}");
                assert!(out.effect_t > 0.0, "effect time advances at tick {i}");
                mid_diff = mid_diff.max(mean_abs_diff(&out.frame, &live));
            } else {
                assert!(!out.effect_clones);
                finished = true;
                break;
            }
        }
        assert!(finished, "clone effect should finish after ~3.6s");
        assert!(mid_diff > 5.0, "clone frames differ from live, max mean diff {mid_diff}");

        // After the clone effect the demo returns to its idle / substitution loop.
        let mut saw_idle = false;
        let mut saw_sub_trigger = false;
        for _ in 0..240 {
            let out = rt.tick(dt);
            if !out.effect_active && !out.effect_clones {
                saw_idle = true;
            }
            if out.triggered && out.effect_active && !out.effect_clones {
                saw_sub_trigger = true;
                break;
            }
        }
        assert!(saw_idle, "idle frames after the clone effect");
        assert!(saw_sub_trigger, "substitution seal fires again in the normal loop");
    }

    #[test]
    fn custom_sprite_upload_renders_selected_custom_kind_in_demo() {
        let mut rt = DemoRuntime::new();
        rt.show_skeleton(false);
        let mut rgba = vec![0u8; 384 * 384 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[20, 220, 50, 255]);
        }
        let upload = Arc::new(rgba);
        rt.set_custom_sprite(Some(upload.clone()));
        rt.set_custom_sprite(Some(upload)); // same pointer: cached, no rebuild
        rt.set_kind(SubstitutionKind::Custom);
        rt.trigger_now();

        let dt = 1.0 / 30.0;
        let mut green_max = 0usize;
        let mut saw_effect = false;
        for _ in 0..160 {
            let out = rt.tick(dt);
            if out.effect_active && !out.effect_clones && out.effect_t > 0.5 && out.effect_t < 1.2 {
                saw_effect = true;
                green_max = green_max.max(bright_green_pixels(&out.frame));
            }
        }
        assert!(saw_effect, "substitution effect ran after trigger_now");
        assert!(green_max > 200, "custom green sprite visible during the effect: {green_max} px");
    }

    #[test]
    fn clearing_or_invalid_custom_sprite_falls_back_without_panicking() {
        let mut rt = DemoRuntime::new();
        rt.set_custom_sprite(Some(Arc::new(vec![1, 2, 3]))); // invalid buffer length
        rt.set_custom_sprite(None);
        rt.set_kind(SubstitutionKind::Custom);
        rt.trigger_now();
        let mut saw_effect = false;
        for _ in 0..120 {
            let out = rt.tick(1.0 / 30.0);
            if out.effect_active && !out.effect_clones {
                saw_effect = true;
                break;
            }
        }
        assert!(saw_effect, "Custom kind without a valid upload still plays using the log fallback");
    }
}
