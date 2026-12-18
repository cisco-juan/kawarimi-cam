//! The "seal" gesture: index and middle fingers extended and pressed together, ring and pinky
//! curled — the two-finger hand seal of a substitution jutsu. `SealTracker` turns per-frame hand
//! landmarks into a held-progress value and a single edge-triggered event.

use crate::frame::smoothstep;
use crate::hand::Hand;

#[derive(Clone, Copy, Debug)]
pub struct SealConfig {
    /// Minimum seal score that counts as holding the seal.
    pub gate: f32,
    /// How long the seal must be held before it fires.
    pub hold_seconds: f32,
    /// How long the score must stay low before the seal can fire again.
    pub release_seconds: f32,
}

impl Default for SealConfig {
    fn default() -> Self {
        Self { gate: 0.68, hold_seconds: 0.35, release_seconds: 0.18 }
    }
}

/// Per-hand measurements behind the seal score (useful for debugging and tests).
#[derive(Clone, Copy, Debug, Default)]
pub struct SealFeatures {
    pub index_extended: f32,
    pub middle_extended: f32,
    pub ring_curled: f32,
    pub pinky_curled: f32,
    pub joined: f32,
    pub score: f32,
    pub tip_gap: f32,
    pub dip_gap: f32,
    pub palm: f32,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn angle_deg(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    let v1 = [a[0] - b[0], a[1] - b[1]];
    let v2 = [c[0] - b[0], c[1] - b[1]];
    let n = (v1[0] * v1[0] + v1[1] * v1[1]).sqrt() * (v2[0] * v2[0] + v2[1] * v2[1]).sqrt();
    if n < 1e-6 {
        return 0.0;
    }
    let cos = ((v1[0] * v2[0] + v1[1] * v2[1]) / n).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

fn angle_between(v1: [f32; 2], v2: [f32; 2]) -> f32 {
    let n = (v1[0] * v1[0] + v1[1] * v1[1]).sqrt() * (v2[0] * v2[0] + v2[1] * v2[1]).sqrt();
    if n < 1e-6 {
        return 0.0;
    }
    let cos = ((v1[0] * v2[0] + v1[1] * v2[1]) / n).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

struct FingerMeasure {
    ratio: f32,
    pip_angle: f32,
}

fn measure_finger(p: &[[f32; 2]; 21], wrist: [f32; 2], mcp: usize, pip: usize, dip: usize, tip: usize) -> FingerMeasure {
    let _ = dip;
    let d_tip = dist(p[tip], wrist);
    let d_pip = dist(p[pip], wrist).max(1e-6);
    FingerMeasure { ratio: d_tip / d_pip, pip_angle: angle_deg(p[mcp], p[pip], p[tip]) }
}

/// Continuous extension score: 1 for a straight finger, 0 for a folded one.
fn extension(m: &FingerMeasure) -> f32 {
    smoothstep(1.02, 1.16, m.ratio) * smoothstep(125.0, 155.0, m.pip_angle)
}

/// Continuous curl score: 1 for a folded finger, 0 for a straight one.
fn curl(m: &FingerMeasure) -> f32 {
    (1.0 - smoothstep(0.95, 1.12, m.ratio)) * (1.0 - smoothstep(110.0, 140.0, m.pip_angle))
}

/// Measure the two-finger seal on one hand. `aspect` is frame width / height so distances are
/// isotropic.
pub fn seal_features(hand: &Hand, aspect: f32) -> SealFeatures {
    let mut p = [[0.0f32; 2]; 21];
    for (i, slot) in p.iter_mut().enumerate() {
        *slot = hand.point(i, aspect);
    }
    let palm = dist(p[0], p[9]);
    if palm < 1e-4 {
        return SealFeatures::default();
    }
    let index = measure_finger(&p, p[0], 5, 6, 7, 8);
    let middle = measure_finger(&p, p[0], 9, 10, 11, 12);
    let ring = measure_finger(&p, p[0], 13, 14, 15, 16);
    let pinky = measure_finger(&p, p[0], 17, 18, 19, 20);

    let tip_gap = dist(p[8], p[12]) / palm;
    let dip_gap = dist(p[7], p[11]) / palm;
    let dir_angle = angle_between([p[8][0] - p[5][0], p[8][1] - p[5][1]], [p[12][0] - p[9][0], p[12][1] - p[9][1]]);

    // Pressed-together fingers: small tip and DIP gaps and nearly parallel directions.
    let joined = (1.0 - smoothstep(0.17, 0.30, tip_gap))
        * (1.0 - smoothstep(0.19, 0.32, dip_gap))
        * (1.0 - smoothstep(15.0, 35.0, dir_angle));

    let index_extended = extension(&index);
    let middle_extended = extension(&middle);
    let ring_curled = curl(&ring);
    let pinky_curled = curl(&pinky);
    let score = index_extended * middle_extended * ring_curled * pinky_curled * joined;

    SealFeatures {
        index_extended,
        middle_extended,
        ring_curled,
        pinky_curled,
        joined,
        score,
        tip_gap,
        dip_gap,
        palm,
    }
}

pub const MAX_HANDS: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct SealUpdate {
    /// Exponential moving average of the best hand's seal score (for HUD meters).
    pub score: f32,
    /// Best raw seal score on this frame.
    pub raw_score: f32,
    /// Hold progress 0..1 (1 while latched and still sealed).
    pub progress: f32,
    /// True when the best raw score is above the gate on this frame.
    pub sealing: bool,
    /// Edge event: fires once per seal after the hold time is reached.
    pub triggered: bool,
    /// Index of the hand with the best score (when `sealing`).
    pub hand: Option<usize>,
    /// Raw score per tracked hand.
    pub per_hand: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct SealTracker {
    pub cfg: SealConfig,
    hold_t: f32,
    release_t: f32,
    latched: bool,
    score_ema: f32,
}

impl Default for SealTracker {
    fn default() -> Self {
        Self::new(SealConfig::default())
    }
}

impl SealTracker {
    pub fn new(cfg: SealConfig) -> Self {
        Self { cfg, hold_t: 0.0, release_t: 0.0, latched: false, score_ema: 0.0 }
    }

    pub fn is_latched(&self) -> bool {
        self.latched
    }

    pub fn reset(&mut self) {
        self.hold_t = 0.0;
        self.release_t = 0.0;
        self.latched = false;
        self.score_ema = 0.0;
    }

    /// Feed the hands seen on this frame (`dt` seconds since the previous update).
    pub fn update(&mut self, hands: &[Hand], aspect: f32, dt: f32) -> SealUpdate {
        let dt = dt.clamp(0.0, 0.25);
        let per_hand: Vec<f32> = hands.iter().take(MAX_HANDS).map(|h| seal_features(h, aspect).score).collect();
        let mut best_i: Option<usize> = None;
        let mut raw = 0.0f32;
        for (i, &s) in per_hand.iter().enumerate() {
            if s > raw {
                raw = s;
                best_i = Some(i);
            }
        }
        // Hysteresis: a latched seal keeps counting while the score stays above 80% of the gate.
        let gate = if self.latched { self.cfg.gate * 0.8 } else { self.cfg.gate };
        let sealing = raw >= gate && best_i.is_some();

        let k = 1.0 - (-dt * 18.0).exp();
        self.score_ema += (raw - self.score_ema) * k;

        let mut triggered = false;
        if sealing {
            self.release_t = 0.0;
            self.hold_t += dt;
            if self.hold_t >= self.cfg.hold_seconds && !self.latched {
                self.latched = true;
                triggered = true;
            }
        } else {
            self.release_t += dt;
            if self.release_t > 0.08 {
                self.hold_t = (self.hold_t - dt * 2.5).max(0.0);
            }
            if self.latched && self.release_t >= self.cfg.release_seconds {
                self.latched = false;
                self.hold_t = 0.0;
            }
            if !self.latched && self.release_t >= self.cfg.release_seconds {
                self.hold_t = 0.0;
            }
        }

        let progress = if self.latched && sealing {
            1.0
        } else {
            (self.hold_t / self.cfg.hold_seconds.max(1e-3)).clamp(0.0, 1.0)
        };

        SealUpdate {
            score: self.score_ema.clamp(0.0, 1.0),
            raw_score: raw,
            progress,
            sealing,
            triggered,
            hand: if sealing { best_i } else { None },
            per_hand,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hand::{Landmark, NUM_LANDMARKS};

    fn set(lm: &mut [Landmark; NUM_LANDMARKS], i: usize, x: f32, y: f32) {
        lm[i] = Landmark { x, y, z: 0.0 };
    }

    /// Straight finger from its MCP to an explicit tip position.
    fn straight_finger(lm: &mut [Landmark; NUM_LANDMARKS], mcp: usize, tip_x: f32, tip_y: f32) {
        let bx = lm[mcp].x;
        let by = lm[mcp].y;
        for (k, idx) in [mcp + 1, mcp + 2, mcp + 3].iter().enumerate() {
            let t = (k + 1) as f32 / 3.0;
            set(lm, *idx, bx + (tip_x - bx) * t, by + (tip_y - by) * t);
        }
    }

    /// Curled finger: PIP rises slightly past the MCP knuckle, then DIP and tip fold back down
    /// toward the palm (much closer to the wrist than the PIP, with a sharp angle at the PIP).
    fn curled_finger(lm: &mut [Landmark; NUM_LANDMARKS], mcp: usize, side: f32) {
        let bx = lm[mcp].x;
        let by = lm[mcp].y;
        set(lm, mcp + 1, bx + side * 0.005, by - 0.025);
        set(lm, mcp + 2, bx + side * 0.010, by + 0.020);
        set(lm, mcp + 3, bx + side * 0.020, by + 0.035);
    }

    /// Build a synthetic 21-landmark hand in a normalized square frame (aspect = 1).
    /// Wrist at (0.5, 0.85), fingers pointing up, palm length ~0.23.
    pub fn synthetic_hand(pose: &str) -> Hand {
        let mut lm = [Landmark::default(); NUM_LANDMARKS];
        // Base joints for a hand pointing up.
        set(&mut lm, 0, 0.50, 0.85); // wrist
        set(&mut lm, 5, 0.42, 0.66); // index mcp
        set(&mut lm, 9, 0.49, 0.64); // middle mcp
        set(&mut lm, 13, 0.56, 0.65); // ring mcp
        set(&mut lm, 17, 0.62, 0.69); // pinky mcp
        // Thumb (irrelevant to the score, keep tucked).
        set(&mut lm, 1, 0.42, 0.80);
        set(&mut lm, 2, 0.38, 0.76);
        set(&mut lm, 3, 0.37, 0.72);
        set(&mut lm, 4, 0.38, 0.69);

        match pose {
            // Two fingers pressed together, ring and pinky curled: the seal.
            "seal" => {
                straight_finger(&mut lm, 5, 0.476, 0.425);
                straight_finger(&mut lm, 9, 0.488, 0.425);
                curled_finger(&mut lm, 13, 1.0);
                curled_finger(&mut lm, 17, 1.0);
            }
            // Same but a gap between index and middle (victory / peace sign).
            "victory" => {
                straight_finger(&mut lm, 5, 0.33, 0.42);
                straight_finger(&mut lm, 9, 0.58, 0.42);
                curled_finger(&mut lm, 13, 1.0);
                curled_finger(&mut lm, 17, 1.0);
            }
            // Open hand with all four fingers extended.
            "open" => {
                straight_finger(&mut lm, 5, 0.37, 0.42);
                straight_finger(&mut lm, 9, 0.48, 0.39);
                straight_finger(&mut lm, 13, 0.59, 0.41);
                straight_finger(&mut lm, 17, 0.68, 0.46);
            }
            // Index only (pointing up).
            "point" => {
                straight_finger(&mut lm, 5, 0.42, 0.42);
                curled_finger(&mut lm, 9, -1.0);
                curled_finger(&mut lm, 13, 1.0);
                curled_finger(&mut lm, 17, 1.0);
            }
            // Seal but ring finger left extended.
            "seal_ring_out" => {
                straight_finger(&mut lm, 5, 0.476, 0.425);
                straight_finger(&mut lm, 9, 0.488, 0.425);
                straight_finger(&mut lm, 13, 0.59, 0.42);
                curled_finger(&mut lm, 17, 1.0);
            }
            _ => panic!("unknown pose {pose}"),
        }
        Hand { landmarks: lm, world: [Landmark::default(); NUM_LANDMARKS], score: 0.99, handedness: 0.5 }
    }

    #[test]
    fn seal_pose_scores_high_and_other_poses_score_low() {
        let seal = seal_features(&synthetic_hand("seal"), 1.0);
        assert!(seal.score > 0.85, "seal score {seal:?}");
        for pose in ["victory", "open", "point", "seal_ring_out"] {
            let f = seal_features(&synthetic_hand(pose), 1.0);
            assert!(f.score < 0.2, "{pose} should not be a seal: {f:?}");
        }
    }

    #[test]
    fn seal_score_is_scale_and_aspect_aware() {
        // Shifting and shrinking the same geometry keeps the score; non-square aspect is handled.
        let h = synthetic_hand("seal");
        let s1 = seal_features(&h, 4.0 / 3.0).score;
        assert!(s1 > 0.8, "aspect-adjusted score {s1}");
        let mut scaled = h.clone();
        for lm in &mut scaled.landmarks {
            lm.x = 0.5 + (lm.x - 0.5) * 0.6;
            lm.y = 0.5 + (lm.y - 0.5) * 0.6;
        }
        let s2 = seal_features(&scaled, 4.0 / 3.0).score;
        assert!((s1 - s2).abs() < 0.05, "scale invariance: {s1} vs {s2}");
    }

    #[test]
    fn tracker_holds_then_fires_once_and_rearms_after_release() {
        let seal = synthetic_hand("seal");
        let open = synthetic_hand("open");
        let mut tracker = SealTracker::default();
        let dt = 1.0 / 30.0;
        // 0.30s: not yet, but progress builds monotonically.
        let mut last = None;
        for _ in 0..9 {
            let u = tracker.update(&[seal.clone()], 1.0, dt);
            assert!(!u.triggered, "should not fire before the hold time");
            assert!(u.sealing);
            last = Some(u);
        }
        let p = last.unwrap().progress;
        assert!(p > 0.8 && p < 1.0, "progress after 0.30s of a 0.35s hold: {p}");
        // A few more frames fire exactly once.
        let mut fired = 0;
        for _ in 0..20 {
            let u = tracker.update(&[seal.clone()], 1.0, dt);
            if u.triggered {
                fired += 1;
            }
        }
        assert_eq!(fired, 1, "holding fires once, not every frame");
        assert!(tracker.is_latched());

        // Releasing with an open hand re-arms.
        for _ in 0..10 {
            let u = tracker.update(&[open.clone()], 1.0, dt);
            assert!(!u.triggered);
        }
        assert!(!tracker.is_latched());

        // A fresh seal fires again.
        let mut fired = 0;
        for _ in 0..20 {
            if tracker.update(&[seal.clone()], 1.0, dt).triggered {
                fired += 1;
            }
        }
        assert_eq!(fired, 1);
    }

    #[test]
    fn tracker_ignores_brief_flicker_and_decays_progress() {
        let seal = synthetic_hand("seal");
        let open = synthetic_hand("open");
        let mut tracker = SealTracker::default();
        let dt = 1.0 / 30.0;
        // Build half the hold, drop for a single frame, continue.
        for _ in 0..5 {
            tracker.update(&[seal.clone()], 1.0, dt);
        }
        let u = tracker.update(&[open.clone()], 1.0, dt);
        assert!(!u.triggered);
        let mut fired = false;
        for _ in 0..14 {
            let u = tracker.update(&[seal.clone()], 1.0, dt);
            fired |= u.triggered;
        }
        assert!(fired, "a single-frame flicker should not lose the seal");
        // Dropping the seal for a while decays progress to zero.
        for _ in 0..30 {
            tracker.update(&[open.clone()], 1.0, dt);
        }
        assert_eq!(tracker.update(&[open.clone()], 1.0, dt).progress, 0.0);
    }
}
