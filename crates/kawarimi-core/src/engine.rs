//! Frame pipeline: hands + matting -> seal tracker -> background capture -> substitution
//! effect -> display frame. Pure CPU, no UI dependencies (unit-testable and reused by the Rune
//! app's worker thread).
//!
//! MODNet matting runs on a dedicated latest-wins thread (`MatteService`), so the compositor loop
//! never waits for the ~100 ms matte: it renders at camera rate with the newest available matte,
//! and asks for a fresh matte only at the instant the effect triggers.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::background::{complete_plate, BackgroundModel};
use crate::effect::{Compositor, ComposeInput, KawarimiEffect};
use crate::frame::{Mask, RgbFrame};
use crate::gesture::{seal_features, CloneSealTracker, CloneSealUpdate, SealConfig, SealTracker, SealUpdate, MAX_HANDS};
use crate::hand::Hand;
use crate::matte::{MatteResult, MatteService};
use crate::models::{HandLandmarker, Segmenter};
use crate::sprites::{SubstitutionKind, SubstitutionSprite};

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
    pub substitution_kind: SubstitutionKind,
    pub max_hands: usize,
    /// Fitted 384x384 RGBA8 bytes for the custom substitution sprite (`None` clears it).
    pub custom_sprite: Option<Arc<Vec<u8>>>,
}

impl Default for ProcessOptions {
    fn default() -> Self {
        Self {
            mirror: true,
            show_skeleton: true,
            sensitivity: Sensitivity::Normal,
            substitution_kind: SubstitutionKind::Log,
            max_hands: 2,
            custom_sprite: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessOutput {
    /// Final display frame (mirrored when requested, with overlays/effect applied).
    pub frame: RgbFrame,
    pub hands_seen: usize,
    pub seal: SealUpdate,
    /// Current two-hand clone-seal tracker output (for the HUD).
    pub clone_seal: CloneSealUpdate,
    pub effect_active: bool,
    /// True while the active effect is the shadow-clones timeline.
    pub effect_clones: bool,
    pub effect_t: f32,
    pub plate_locked: bool,
    pub plate_clean: bool,
    pub plate_coverage: f32,
    pub countdown: Option<f32>,
    /// Person coverage of the latest matte.
    pub coverage: f32,
    pub hands_ms: f32,
    /// Time of the newest matte completed on this frame (0 if the matte thread did not finish a
    /// new one during this frame).
    pub seg_ms: f32,
    /// Effects that fired on this frame (for UI flourishes), substitution or clones.
    pub triggered: bool,
    /// True when the shadow-clones effect fired on this frame.
    pub triggered_clones: bool,
}

pub struct JutsuEngine {
    hands: HandLandmarker,
    matte: MatteService,
    background: BackgroundModel,
    tracker: SealTracker,
    clone_tracker: CloneSealTracker,
    effect: KawarimiEffect,
    compositor: Compositor,
    mask: Option<MatteResult>,
    frame_seq: u64,
    fx_plate: Option<RgbFrame>,
    fx_seed: u32,
    manual_trigger: bool,
    manual_clone_trigger: bool,
    applied_custom: Option<Arc<Vec<u8>>>,
    sensitivity: Sensitivity,
    last_hands_ms: f32,
    last_mask_seq_seen: u64,
}

impl JutsuEngine {
    pub fn new(hand_threads: usize, seg_threads: usize, width: usize, height: usize) -> Result<Self, String> {
        let hands = HandLandmarker::new(hand_threads)?;
        let segmenter = Segmenter::new(seg_threads)?;
        let matte = MatteService::new(segmenter);
        let seal_cfg = Sensitivity::Normal.seal_config();
        Ok(Self {
            hands,
            matte,
            background: BackgroundModel::new(width, height),
            tracker: SealTracker::new(seal_cfg),
            clone_tracker: CloneSealTracker::new(seal_cfg),
            effect: KawarimiEffect::new(),
            compositor: Compositor::new(),
            mask: None,
            frame_seq: 0,
            fx_plate: None,
            fx_seed: 0x9e37_79b9,
            manual_trigger: false,
            manual_clone_trigger: false,
            applied_custom: None,
            sensitivity: Sensitivity::Normal,
            last_hands_ms: 0.0,
            last_mask_seq_seen: 0,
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

    /// True once at least one matte from the matte thread is available (used to time the
    /// automatic recapture countdown slightly after start-up).
    pub fn has_matte(&self) -> bool {
        self.mask.is_some()
    }

    /// Start the 3-second "step out of frame" recapture countdown.
    pub fn begin_recapture(&mut self) {
        self.background.begin_recapture();
    }

    /// Fire the substitution effect now (used by the "Trigger effect" button / Space key).
    pub fn request_trigger(&mut self) {
        self.manual_trigger = true;
    }

    /// Fire the shadow-clones effect now (manual trigger; consumed on the next frame if the
    /// effect is not already active).
    pub fn request_clone_trigger(&mut self) {
        self.manual_clone_trigger = true;
    }

    /// Rebuild the compositor's custom sprite only when the uploaded buffer pointer changes.
    fn apply_custom_sprite(&mut self, upload: Option<&Arc<Vec<u8>>>) {
        let unchanged = match (&self.applied_custom, upload) {
            (None, None) => true,
            (Some(applied), Some(new)) => Arc::ptr_eq(applied, new),
            _ => false,
        };
        if unchanged {
            return;
        }
        let sprite = upload.and_then(|bytes| SubstitutionSprite::from_canvas_rgba(384, 384, bytes.as_slice()));
        self.compositor.set_custom_sprite(sprite);
        self.applied_custom = upload.cloned();
    }

    /// Block (bounded) until the matte thread delivers a matte for `frame_seq`.
    fn wait_fresh_matte(&mut self, frame_seq: u64, timeout: Duration) {
        if let Some(fresh) = self.matte.wait_for(frame_seq, timeout) {
            if self.mask.as_ref().map_or(true, |m| fresh.seq >= m.seq) {
                self.last_mask_seq_seen = fresh.seq;
                self.mask = Some(fresh);
            }
        }
    }

    pub fn process(&mut self, frame: RgbFrame, dt: f32, opts: &ProcessOptions) -> ProcessOutput {
        if opts.sensitivity != self.sensitivity {
            self.sensitivity = opts.sensitivity;
            let cfg = opts.sensitivity.seal_config();
            self.tracker.cfg = cfg;
            self.clone_tracker.cfg = cfg;
        }
        if opts.substitution_kind != self.effect.kind {
            self.effect.set_kind(opts.substitution_kind);
        }
        self.apply_custom_sprite(opts.custom_sprite.as_ref());

        // 0. Hand the frame to the matte thread (latest-wins); collect any newly finished matte.
        self.frame_seq += 1;
        let seq = self.frame_seq;
        self.matte.submit(seq, frame.clone());
        let mut seg_ms = 0.0;
        if let Some(latest) = self.matte.latest() {
            if latest.seq > self.last_mask_seq_seen {
                self.last_mask_seq_seen = latest.seq;
                seg_ms = latest.ms;
                self.mask = Some(latest);
            }
        }

        // 1. Hands (every frame).
        let t_hands = Instant::now();
        let hands: Vec<Hand> = self.hands.detect(&frame, opts.max_hands.max(1)).unwrap_or_default();
        self.last_hands_ms = t_hands.elapsed().as_secs_f32() * 1000.0;

        // 2. Seal trackers. The two-hand clone seal runs first and always sees every hand.
        //    The single-hand substitution tracker only sees a hand when exactly one hand is
        //    in frame: with zero, two (e.g. a crossed clone pair) or more hands it decays on
        //    an empty input so each hand's two-finger shape cannot fire a substitution on its
        //    own. `per_hand` is zeroed for the skeleton overlay unless exactly one hand is
        //    present (clone-pair glow comes from `clone_seal` separately).
        let aspect = frame.width as f32 / frame.height.max(1) as f32;
        let clone_seal = self.clone_tracker.update(&hands, aspect, dt);
        let clone_gate = self.clone_tracker.cfg.gate;
        let single_hand = single_hand_seal_active(hands.len());
        let seal = if single_hand && !clone_seal_in_play(&clone_seal, clone_gate) {
            self.tracker.update(&hands, aspect, dt)
        } else {
            let mut s = self.tracker.update(&[], aspect, dt);
            s.per_hand = if single_hand {
                hands.iter().take(MAX_HANDS).map(|h| seal_features(h, aspect).score).collect()
            } else {
                vec![0.0; hands.len().min(MAX_HANDS)]
            };
            s
        };
        let manual_sub = std::mem::take(&mut self.manual_trigger);
        let manual_clone = std::mem::take(&mut self.manual_clone_trigger);

        // 3. Background plate capture, using the freshest matte we have.
        if let Some(m) = &self.mask {
            self.background.observe(&frame, &m.mask, dt);
        }

        // 4. Fire the effect. The matte thread runs continuously (~8 Hz), so the latest matte
        //    already reflects the held seal pose; only at cold start (no matte yet) do we wait
        //    briefly for the first one so the effect never starts maskless. Clone triggers take
        //    precedence over a single-hand seal on the same frame.
        let mut triggered = false;
        let mut triggered_clones = false;
        if !self.effect.active {
            let clone_fire = clone_seal.triggered || manual_clone;
            let sub_fire = seal.triggered || manual_sub;
            if clone_fire || sub_fire {
                if self.mask.is_none() {
                    self.wait_fresh_matte(seq, Duration::from_millis(450));
                }
                let current_mask: Option<Arc<Mask>> = self.mask.as_ref().map(|m| m.mask.clone());
                let plate = if let Some(p) = self.background.plate() {
                    p.frame()
                } else if let Some(mask) = &current_mask {
                    // No clean plate yet: use everything collected so far plus this frame's
                    // background pixels, and reconstruct the person area by inpainting from
                    // the surrounding room.
                    self.background.plate_from_history_with(Some((&frame, mask))).frame()
                } else {
                    RgbFrame::filled(frame.width, frame.height, [20, 24, 34])
                };
                self.fx_plate = Some(plate);
                self.fx_seed = self.fx_seed.wrapping_mul(1664525).wrapping_add(1013904223);
                if clone_fire {
                    if let Some(mask) = &current_mask {
                        self.effect.trigger_clones(mask, self.fx_seed);
                    } else {
                        // No matte even after waiting: an empty mask still triggers the clone
                        // effect with its centred fallback anchor.
                        let fallback = Mask::new(frame.width, frame.height);
                        self.effect.trigger_clones(&fallback, self.fx_seed);
                    }
                    triggered = true;
                    triggered_clones = true;
                } else {
                    if let Some(mask) = &current_mask {
                        self.effect.trigger_for_mask(mask, self.fx_seed);
                    } else {
                        self.effect.trigger([0.5, 0.92], 0.55, self.fx_seed);
                    }
                    triggered = true;
                }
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
            let mask_ref = self.mask.as_ref().map(|m| m.mask.as_ref());
            let input = ComposeInput {
                frame: &frame,
                mask: mask_ref,
                hands: &hands,
                seal: Some(&seal),
                clone_seal: Some(&clone_seal),
                plate,
                fx: &self.effect,
            };
            self.compositor.compose(&input, &mut out);
        }
        if opts.mirror {
            out = out.flip_horizontal();
        }

        let (plate_locked, plate_clean, plate_coverage) = match self.background.plate() {
            Some(p) => (true, p.clean, p.coverage),
            None => (false, false, self.background.collected_coverage()),
        };
        let coverage = self.mask.as_ref().map(|m| m.mask.coverage(0.45)).unwrap_or(0.0);
        let effect_clones = self.effect.active && self.effect.is_clones();

        ProcessOutput {
            frame: out,
            hands_seen: hands.len(),
            seal,
            clone_seal,
            effect_active: self.effect.active,
            effect_clones,
            effect_t: self.effect.t,
            plate_locked,
            plate_clean,
            plate_coverage,
            countdown: self.background.countdown,
            coverage,
            hands_ms: self.last_hands_ms,
            seg_ms,
            triggered,
            triggered_clones,
        }
    }

    /// Run one frame through the matte thread synchronously (still-image tooling).
    pub fn segment_sync(&mut self, frame: &RgbFrame) -> Result<Arc<Mask>, String> {
        self.frame_seq += 1;
        let seq = self.frame_seq;
        self.matte.submit(seq, frame.clone());
        self.matte.wait_for(seq, Duration::from_secs(5)).map(|r| r.mask).ok_or_else(|| "matte worker timed out".to_string())
    }

    /// Detect hands on a still frame (still-image tooling).
    pub fn detect_hands(&mut self, frame: &RgbFrame, max_hands: usize) -> Vec<Hand> {
        self.hands.detect(frame, max_hands).unwrap_or_default()
    }
}

/// True when the frame has exactly one hand, the only case where the single-hand substitution
/// seal is allowed to run. Zero hands let the tracker decay; two or more hands (e.g. a crossed
/// clone pair) must not let each hand's two-finger shape fire a substitution on its own.
pub(crate) fn single_hand_seal_active(hands_seen: usize) -> bool {
    hands_seen == 1
}

/// True when the two-hand clone seal is in play and the single-hand seal must yield. Both
/// hands of a crossed pair individually look like the one-hand two-finger seal, so yield once
/// the clone score starts approaching the gate (or is already sealing/latched).
pub(crate) fn clone_seal_in_play(clone: &CloneSealUpdate, gate: f32) -> bool {
    clone.sealing || clone.raw_score >= 0.5 * gate
}

/// Render a single still image through the effect for `--probe-image` (testing/demo tool):
/// segment the person, treat the visible background as the plate (inpainting the person area),
/// trigger the substitution and return the composed frame at `t` seconds.
pub fn probe_image_effect(engine: &mut JutsuEngine, frame: &RgbFrame, t: f32, seed: u32) -> Result<(RgbFrame, Mask, [f32; 2]), String> {
    let mask = engine.segment_sync(frame)?;
    let plate = complete_plate(frame, &mask);
    let mut fx = KawarimiEffect::new();
    fx.trigger_for_mask(&mask, seed);
    let anchor = fx.anchor;
    fx.t = t;
    let plate_frame = plate.frame();
    let mut out = RgbFrame::new(frame.width, frame.height);
    let hands = engine.detect_hands(frame, 2);
    let input = ComposeInput { frame, mask: Some(&mask), hands: &hands, seal: None, clone_seal: None, plate: Some(&plate_frame), fx: &fx };
    engine.compositor.compose(&input, &mut out);
    Ok((out, (*mask).clone(), anchor))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_hand;
    use crate::gesture::SealConfig;
    use crate::hand::{Hand, Landmark, NUM_LANDMARKS};

    fn rotate_hand_about_bundle_mid(base: &Hand, aspect: f32, rot_deg: f32) -> Hand {
        let mut src = [[0.0f32; 2]; NUM_LANDMARKS];
        for (i, slot) in src.iter_mut().enumerate() {
            *slot = base.point(i, aspect);
        }
        let mcp = [(src[5][0] + src[9][0]) * 0.5, (src[5][1] + src[9][1]) * 0.5];
        let tip = [(src[8][0] + src[12][0]) * 0.5, (src[8][1] + src[12][1]) * 0.5];
        let mid = [(mcp[0] + tip[0]) * 0.5, (mcp[1] + tip[1]) * 0.5];
        let (s, c) = rot_deg.to_radians().sin_cos();
        let mut out = base.clone();
        for i in 0..NUM_LANDMARKS {
            let dx = src[i][0] - mid[0];
            let dy = src[i][1] - mid[1];
            out.landmarks[i] = Landmark {
                x: (mid[0] + c * dx - s * dy) / aspect,
                y: mid[1] + s * dx + c * dy,
                z: 0.0,
            };
        }
        out
    }

    #[test]
    fn clone_seal_in_play_suppresses_single_hand_only_for_crossed_pair() {
        let aspect = 640.0 / 480.0;
        let cfg = SealConfig::default();
        let dt = 1.0 / 30.0;

        // One sealing hand never scores as a clone seal, so the single-hand seal is untouched.
        let mut single_tracker = CloneSealTracker::new(cfg);
        let single = single_tracker.update(&[demo_hand(true)], aspect, dt);
        assert_eq!(single.raw_score, 0.0);
        assert!(!single.sealing);
        assert!(!clone_seal_in_play(&single, cfg.gate));

        // Two crossed seal hands are in play as soon as the clone score builds.
        let base = demo_hand(true);
        let a = rotate_hand_about_bundle_mid(&base, aspect, 80.0);
        let b = rotate_hand_about_bundle_mid(&base, aspect, -10.0);
        let mut crossed_tracker = CloneSealTracker::new(cfg);
        let mut crossed = CloneSealUpdate::default();
        for _ in 0..30 {
            crossed = crossed_tracker.update(&[a.clone(), b.clone()], aspect, dt);
            assert!(clone_seal_in_play(&crossed, cfg.gate), "crossed seal in play: {crossed:?}");
        }
        assert!(crossed.triggered || crossed_tracker.is_latched(), "crossed hold triggers: {crossed:?}");

        // Half-gate threshold: near the gate suppresses even before `sealing`; low noise does not.
        let near = CloneSealUpdate { raw_score: 0.5 * cfg.gate + 0.01, ..Default::default() };
        assert!(clone_seal_in_play(&near, cfg.gate));
        let low = CloneSealUpdate { raw_score: 0.5 * cfg.gate - 0.05, ..Default::default() };
        assert!(!clone_seal_in_play(&low, cfg.gate));
        assert!(clone_seal_in_play(&CloneSealUpdate { sealing: true, ..Default::default() }, cfg.gate));
        assert!(!clone_seal_in_play(&CloneSealUpdate::default(), cfg.gate));
    }

    #[test]
    fn single_hand_seal_active_requires_exactly_one_hand() {
        assert!(single_hand_seal_active(1));
        assert!(!single_hand_seal_active(0));
        assert!(!single_hand_seal_active(2));
        assert!(!single_hand_seal_active(3));
    }

    #[test]
    fn two_sealing_hands_do_not_fire_single_hand_seal_while_one_hand_does() {
        let aspect = 640.0 / 480.0;
        let cfg = SealConfig::default();
        let dt = 1.0 / 30.0;
        let seal_hand = demo_hand(true);
        assert!(
            seal_features(&seal_hand, aspect).score >= cfg.gate,
            "demo seal hand must pass the single-hand gate on its own"
        );

        // Two sealing hands in frame: the single-hand tracker is fed an empty slice and decays
        // without ever sealing or firing, even though either hand alone would pass the gate.
        let pair = [seal_hand.clone(), seal_hand.clone()];
        let mut pair_tracker = SealTracker::new(cfg);
        let mut pair_update = SealUpdate::default();
        for _ in 0..30 {
            let feed: &[Hand] = if single_hand_seal_active(pair.len()) { &pair } else { &[] };
            pair_update = pair_tracker.update(feed, aspect, dt);
            assert!(!pair_update.sealing, "two hands must not seal: {pair_update:?}");
            assert!(!pair_update.triggered, "two hands must not trigger: {pair_update:?}");
        }
        assert_eq!(pair_update.raw_score, 0.0);
        assert_eq!(pair_update.score, 0.0);
        assert_eq!(pair_update.progress, 0.0);
        assert!(!pair_tracker.is_latched());

        // One sealing hand in frame: the single-hand tracker runs and fires after the hold time.
        let single = [seal_hand.clone()];
        let mut single_tracker = SealTracker::new(cfg);
        let mut single_update = SealUpdate::default();
        let mut fired = false;
        for _ in 0..30 {
            let feed: &[Hand] = if single_hand_seal_active(single.len()) { &single } else { &[] };
            single_update = single_tracker.update(feed, aspect, dt);
            if single_update.triggered {
                fired = true;
            }
        }
        assert!(fired, "one hand should fire the single-hand seal: {single_update:?}");
        assert!(single_update.sealing, "one hand should still be sealing: {single_update:?}");
    }
}
