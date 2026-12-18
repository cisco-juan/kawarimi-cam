//! Animated `--demo` feed: the demo ninja raises an open hand, seals, casts the substitution
//! effect, holds the latch while the seal is kept, releases, and loops. It drives the same seal
//! tracker, effect and compositor as the camera pipeline.

use crate::demo::{demo_hand, DemoKit, DEMO_H, DEMO_W};
use crate::effect::{Compositor, ComposeInput, KawarimiEffect};
use crate::frame::RgbFrame;
use crate::gesture::{SealTracker, SealUpdate};
use crate::hand::Hand;
use crate::sprites::SubstitutionKind;

pub struct DemoOutput {
    pub frame: RgbFrame,
    pub hands: Vec<Hand>,
    pub seal: SealUpdate,
    pub effect_active: bool,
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
        }
    }

    pub fn show_skeleton(&mut self, on: bool) {
        self.compositor.show_skeleton = on;
    }

    pub fn set_kind(&mut self, kind: SubstitutionKind) {
        self.fx.set_kind(kind);
    }

    pub fn trigger_now(&mut self) {
        self.countdown = None;
        self.timer = 1.4;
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

        if self.fx.active {
            self.fx.update(dt);
            // Keep feeding the seal hand so the tracker stays latched while the effect plays.
            let seal_hand = demo_hand(true);
            self.tracker.update(&[seal_hand.clone()], aspect, dt);
            let (frame, mask) = self.kit.frame(Some(&seal_hand));
            let mut out = RgbFrame::new(DEMO_W, DEMO_H);
            let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[], seal: None, plate: self.fx_plate.as_ref(), fx: &self.fx };
            self.compositor.compose(&input, &mut out);
            let seal = SealUpdate { score: 0.97, raw_score: 0.99, progress: 1.0, sealing: true, triggered: false, hand: Some(0), per_hand: vec![0.99] };
            if !self.fx.active {
                // Effect done: reset the latch cycle.
                self.tracker.reset();
                self.fx_plate = None;
                self.timer = 0.0;
            }
            return DemoOutput { frame: out, hands: vec![], seal, effect_active: self.fx.active, effect_t: self.fx.t, triggered: false, plate_ok: true, countdown };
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
            let input = ComposeInput { frame: &frame2, mask: Some(&mask2), hands: &[], seal: None, plate: self.fx_plate.as_ref(), fx: &self.fx };
            self.compositor.compose(&input, &mut out);
            return DemoOutput { frame: out, hands: vec![], seal, effect_active: true, effect_t: 0.0, triggered: true, plate_ok: true, countdown };
        }
        // Idle / sealing frame with skeleton overlay.
        let mut out = RgbFrame::new(DEMO_W, DEMO_H);
        let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand.clone()], seal: Some(&seal), plate: None, fx: &self.fx };
        self.compositor.compose(&input, &mut out);
        DemoOutput { frame: out, hands: vec![hand], seal, effect_active: false, effect_t: 0.0, triggered: false, plate_ok: true, countdown }
    }
}

impl Default for DemoRuntime {
    fn default() -> Self {
        Self::new()
    }
}
