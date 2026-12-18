//! Frame pipeline: hands + matting -> seal tracker -> background capture -> substitution
//! effect -> display frame. Pure CPU, synchronous, no UI dependencies (unit-testable and reused
//! by the Rune app's worker thread).

use std::time::Instant;

use crate::background::{complete_plate, BackgroundModel};
use crate::effect::{Compositor, ComposeInput, KawarimiEffect};
use crate::frame::{Mask, RgbFrame};
use crate::gesture::{SealConfig, SealTracker, SealUpdate};
use crate::hand::Hand;
use crate::models::Engine as Models;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensitivity {
    Easy,
    Normal,
    Strict,
}

impl Sensitivity {
    pub fn seal_config(self) -> SealConfig {
        match self {
            Sensitivity::Easy => SealConfig { gate: 0.52, hold_seconds: 0.28, release_seconds: 0.16 },
            Sensitivity::Normal => SealConfig { gate: 0.68, hold_seconds: 0.35, release_seconds: 0.18 },
            Sensitivity::Strict => SealConfig { gate: 0.82, hold_seconds: 0.42, release_seconds: 0.22 },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sensitivity::Easy => "Easy",
            Sensitivity::Normal => "Normal",
            Sensitivity::Strict => "Strict",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Sensitivity::Easy,
            2 => Sensitivity::Strict,
            _ => Sensitivity::Normal,
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Sensitivity::Easy => 0,
            Sensitivity::Normal => 1,
            Sensitivity::Strict => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessOptions {
    pub mirror: bool,
    pub show_skeleton: bool,
    pub sensitivity: Sensitivity,
    pub max_hands: usize,
    /// Minimum seconds between MODNet passes (the matte is reused in between).
    pub seg_interval: f32,
}

impl Default for ProcessOptions {
    fn default() -> Self {
        Self { mirror: true, show_skeleton: true, sensitivity: Sensitivity::Normal, max_hands: 2, seg_interval: 0.22 }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessOutput {
    /// Final display frame (mirrored when requested, with overlays/effect applied).
    pub frame: RgbFrame,
    pub hands_seen: usize,
    pub seal: SealUpdate,
    pub effect_active: bool,
    pub effect_t: f32,
    pub plate_locked: bool,
    pub plate_clean: bool,
    pub plate_coverage: f32,
    pub countdown: Option<f32>,
    /// Person coverage of the latest matte.
    pub coverage: f32,
    pub hands_ms: f32,
    pub seg_ms: f32,
    /// Effects that fired on this frame (for UI flourishes).
    pub triggered: bool,
}

pub struct JutsuEngine {
    models: Models,
    background: BackgroundModel,
    tracker: SealTracker,
    effect: KawarimiEffect,
    compositor: Compositor,
    mask: Option<Mask>,
    seg_accum: f32,
    fx_plate: Option<RgbFrame>,
    fx_seed: u32,
    manual_trigger: bool,
    sensitivity: Sensitivity,
    last_hands_ms: f32,
    last_seg_ms: f32,
}

impl JutsuEngine {
    pub fn new(hand_threads: usize, seg_threads: usize, width: usize, height: usize) -> Result<Self, String> {
        let models = Models::new(hand_threads, seg_threads)?;
        Ok(Self {
            models,
            background: BackgroundModel::new(width, height),
            tracker: SealTracker::default(),
            effect: KawarimiEffect::new(),
            compositor: Compositor::new(),
            mask: None,
            seg_accum: 1e9,
            fx_plate: None,
            fx_seed: 0x9e37_79b9,
            manual_trigger: false,
            sensitivity: Sensitivity::Normal,
            last_hands_ms: 0.0,
            last_seg_ms: 0.0,
        })
    }

    pub fn background(&self) -> &BackgroundModel {
        &self.background
    }

    pub fn effect(&self) -> &KawarimiEffect {
        &self.effect
    }

    pub fn is_effect_active(&self) -> bool {
        self.effect.active
    }

    /// Start the 3-second "step out of frame" recapture countdown.
    pub fn begin_recapture(&mut self) {
        self.background.begin_recapture();
    }

    /// Fire the substitution effect now (used by the "Trigger effect" button / Space key).
    pub fn request_trigger(&mut self) {
        self.manual_trigger = true;
    }

    pub fn set_compositor_options(&mut self, show_skeleton: bool) {
        self.compositor.show_skeleton = show_skeleton;
    }

    /// Cheap per-frame pass used by callers that only need to look at the live feed, e.g. the
    /// camera preview while the worker warms up. (Kept public for tooling.)
    pub fn process(&mut self, frame: RgbFrame, dt: f32, opts: &ProcessOptions) -> ProcessOutput {
        let aspect_check = frame.width as f32 / frame.height.max(1) as f32;
        let _ = aspect_check;
        if opts.sensitivity != self.sensitivity {
            self.sensitivity = opts.sensitivity;
            self.tracker.cfg = opts.sensitivity.seal_config();
        }

        // 1. Hands (every frame).
        let t_hands = Instant::now();
        let hands: Vec<Hand> = self.models.hands.detect(&frame, opts.max_hands.max(1)).unwrap_or_default();
        self.last_hands_ms = t_hands.elapsed().as_secs_f32() * 1000.0;

        // 2. Seal tracker.
        let aspect = frame.width as f32 / frame.height.max(1) as f32;
        let seal = self.tracker.update(&hands, aspect, dt);
        let mut triggered = seal.triggered;
        if self.manual_trigger {
            self.manual_trigger = false;
            if !self.effect.active {
                triggered = true;
            }
        }

        // 3. Person matte (throttled; reused in between, but always refreshed on a trigger frame
        // so the substitution starts from the sharpest mask).
        self.seg_accum += dt.max(0.0);
        let interval = if self.effect.active { opts.seg_interval.min(0.18) } else { opts.seg_interval };
        let due = self.mask.is_none() || self.seg_accum >= interval || (triggered && !self.effect.active);
        let mut seg_ms = 0.0;
        if due {
            self.seg_accum = 0.0;
            let t_seg = Instant::now();
            if let Ok(m) = self.models.segmenter.segment(&frame) {
                self.mask = Some(m);
            }
            seg_ms = t_seg.elapsed().as_secs_f32() * 1000.0;
            self.last_seg_ms = seg_ms;
        }

        // 4. Background plate capture.
        if let Some(mask) = &self.mask {
            self.background.observe(&frame, mask, dt);
        }

        // 4b. Fire the effect (after the matte refresh so the mask is current).
        if triggered && !self.effect.active {
            self.compositor.show_skeleton = opts.show_skeleton;
            let plate = if let Some(p) = self.background.plate() {
                p.frame()
            } else if let Some(mask) = &self.mask {
                // No clean plate yet: keep the visible background and fill the person area by
                // bleeding the surrounding room colours inward.
                complete_plate(&frame, mask).frame()
            } else {
                RgbFrame::filled(frame.width, frame.height, [20, 24, 34])
            };
            self.fx_plate = Some(plate);
            self.fx_seed = self.fx_seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if let Some(mask) = &self.mask {
                self.effect.trigger_for_mask(mask, self.fx_seed);
            } else {
                self.effect.trigger([0.5, 0.92], 0.55, self.fx_seed);
            }
        }

        // 5. Advance the effect timeline.
        if self.effect.active {
            self.effect.update(dt);
            if !self.effect.active {
                self.fx_plate = None;
            }
        }

        // 6. Composite + optional mirror.
        let mut out = RgbFrame::new(frame.width, frame.height);
        self.compositor.show_skeleton = opts.show_skeleton;
        {
            let plate = if self.effect.active { self.fx_plate.as_ref() } else { None };
            let input = ComposeInput { frame: &frame, mask: self.mask.as_ref(), hands: &hands, seal: Some(&seal), plate, fx: &self.effect };
            self.compositor.compose(&input, &mut out);
        }
        if opts.mirror {
            out = out.flip_horizontal();
        }

        let (plate_locked, plate_clean, plate_coverage) = match self.background.plate() {
            Some(p) => (true, p.clean, p.coverage),
            None => (false, false, self.background.collected_coverage()),
        };
        let coverage = self.mask.as_ref().map(|m| m.coverage(0.45)).unwrap_or(0.0);

        ProcessOutput {
            frame: out,
            hands_seen: hands.len(),
            seal,
            effect_active: self.effect.active,
            effect_t: self.effect.t,
            plate_locked,
            plate_clean,
            plate_coverage,
            countdown: self.background.countdown,
            coverage,
            hands_ms: self.last_hands_ms,
            seg_ms,
            triggered,
        }
    }
}

/// Render a single still image through the effect for `--probe-image` (testing/demo tool):
/// segment the person, treat the visible background as the plate (blur-filling the person),
/// trigger the substitution and return the composed frame at `t` seconds.
pub fn probe_image_effect(engine: &mut JutsuEngine, frame: &RgbFrame, t: f32, seed: u32) -> Result<(RgbFrame, Mask, [f32; 2]), String> {
    let mask = engine.models.segmenter.segment(frame)?;
    let plate = complete_plate(frame, &mask);
    let mut fx = KawarimiEffect::new();
    fx.trigger_for_mask(&mask, seed);
    let anchor = fx.anchor;
    fx.t = t;
    let plate_frame = plate.frame();
    let mut out = RgbFrame::new(frame.width, frame.height);
    let hands: Vec<Hand> = engine.models.hands.detect(frame, 2).unwrap_or_default();
    let input = ComposeInput { frame, mask: Some(&mask), hands: &hands, seal: None, plate: Some(&plate_frame), fx: &fx };
    engine.compositor.compose(&input, &mut out);
    Ok((out, mask, anchor))
}
