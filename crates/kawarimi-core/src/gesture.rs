//! The "seal" gesture: index and middle fingers extended and pressed together, ring and pinky
//! curled — the two-finger hand seal of a substitution jutsu. `SealTracker` turns per-frame hand
//! landmarks into a held-progress value and a single edge-triggered event.
//!
//! `clone_seal_features` and `CloneSealTracker` recognize the two-hand shadow-clone seal: both
//! hands make the two-finger seal and their extended fingers cross in an X in front of the body.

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

/// Per-pair measurements behind the two-hand clone seal (shadow-clone jutsu) score.
#[derive(Clone, Copy, Debug, Default)]
pub struct CloneSealFeatures {
    /// Seal features of the first hand in the chosen pair.
    pub hand_a: SealFeatures,
    /// Seal features of the second hand in the chosen pair.
    pub hand_b: SealFeatures,
    /// 1 when the two extended-finger bundles are perpendicular, 0 when parallel or
    /// anti-parallel: `|sin(angle)|` between the bundle direction vectors.
    pub cross: f32,
    /// 1 when the extended-finger segments intersect or nearly touch, fading to 0 when their
    /// normalized segment-to-segment distance reaches 0.6 palm lengths.
    pub overlap: f32,
    /// Continuous 0..1 combined score:
    /// `min(hand_a.score, hand_b.score) * cross * overlap * proximity`.
    pub score: f32,
    /// Indices of the highest-scoring hand pair in the input slice, always ordered `a < b`.
    /// `None` when the input has fewer than two hands.
    pub hands: Option<(usize, usize)>,
}

/// Extended-finger bundle of one hand: midpoint of index/middle MCPs (5, 9) to midpoint of
/// index/middle tips (8, 12), plus its normalized direction.
#[derive(Clone, Copy)]
struct FingerBundle {
    mcp: [f32; 2],
    tip: [f32; 2],
    dir: Option<[f32; 2]>,
}

fn finger_bundle(hand: &Hand, aspect: f32) -> FingerBundle {
    let p5 = hand.point(5, aspect);
    let p8 = hand.point(8, aspect);
    let p9 = hand.point(9, aspect);
    let p12 = hand.point(12, aspect);
    let mcp = [(p5[0] + p9[0]) * 0.5, (p5[1] + p9[1]) * 0.5];
    let tip = [(p8[0] + p12[0]) * 0.5, (p8[1] + p12[1]) * 0.5];
    let v = [tip[0] - mcp[0], tip[1] - mcp[1]];
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    let dir = if len > 1e-6 { Some([v[0] / len, v[1] / len]) } else { None };
    FingerBundle { mcp, tip, dir }
}

fn sub2(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn point_segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = sub2(b, a);
    let len2 = dot2(ab, ab);
    if len2 < 1e-12 {
        return dist(p, a);
    }
    let t = (dot2(sub2(p, a), ab) / len2).clamp(0.0, 1.0);
    let proj = [a[0] + ab[0] * t, a[1] + ab[1] * t];
    dist(p, proj)
}

fn on_segment(a: [f32; 2], b: [f32; 2], p: [f32; 2], eps: f32) -> bool {
    let min_x = a[0].min(b[0]) - eps;
    let max_x = a[0].max(b[0]) + eps;
    let min_y = a[1].min(b[1]) - eps;
    let max_y = a[1].max(b[1]) + eps;
    p[0] >= min_x && p[0] <= max_x && p[1] >= min_y && p[1] <= max_y
}

fn segments_intersect(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    const EPS: f32 = 1e-6;
    let ab = sub2(b, a);
    let cd = sub2(d, c);
    let d1 = cross2(ab, sub2(c, a));
    let d2 = cross2(ab, sub2(d, a));
    let d3 = cross2(cd, sub2(a, c));
    let d4 = cross2(cd, sub2(b, c));
    if ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
    {
        return true;
    }
    if d1.abs() <= EPS && on_segment(a, b, c, EPS) {
        return true;
    }
    if d2.abs() <= EPS && on_segment(a, b, d, EPS) {
        return true;
    }
    if d3.abs() <= EPS && on_segment(c, d, a, EPS) {
        return true;
    }
    if d4.abs() <= EPS && on_segment(c, d, b, EPS) {
        return true;
    }
    false
}

fn segment_distance(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> f32 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

struct PairGeometry {
    cross: f32,
    overlap: f32,
    proximity: f32,
}

/// Crossing, overlap and hand-proximity factors for one candidate pair. All distances are
/// normalized by the mean palm length, so the result is scale and aspect invariant.
fn pair_geometry(
    a: &SealFeatures,
    b: &SealFeatures,
    sa: &FingerBundle,
    sb: &FingerBundle,
) -> PairGeometry {
    let mean_palm = (a.palm + b.palm) * 0.5;
    if mean_palm < 1e-4 {
        return PairGeometry { cross: 0.0, overlap: 0.0, proximity: 0.0 };
    }

    let cross = match (sa.dir, sb.dir) {
        (Some(da), Some(db)) => cross2(da, db).abs().clamp(0.0, 1.0),
        _ => 0.0,
    };

    let gap = segment_distance(sa.mcp, sa.tip, sb.mcp, sb.tip) / mean_palm;
    let overlap = 1.0 - smoothstep(0.08, 0.60, gap);

    let mid_a = [(sa.mcp[0] + sa.tip[0]) * 0.5, (sa.mcp[1] + sa.tip[1]) * 0.5];
    let mid_b = [(sb.mcp[0] + sb.tip[0]) * 0.5, (sb.mcp[1] + sb.tip[1]) * 0.5];
    let mid_gap = dist(mid_a, mid_b) / mean_palm;
    let proximity = 1.0 - smoothstep(0.90, 1.80, mid_gap);

    PairGeometry { cross, overlap, proximity }
}

/// Recognize the two-hand clone seal across every hand pair in the slice. Both hands must make
/// the two-finger seal, their extended-finger bundles must be roughly perpendicular (right
/// angles score highest, parallel and anti-parallel directions score zero) and intersect or
/// nearly touch near the fingers. The highest-scoring pair is returned with indices ordered
/// `a < b`; fewer than two hands yield a default (zero) feature set with `hands: None`.
pub fn clone_seal_features(hands: &[Hand], aspect: f32) -> CloneSealFeatures {
    if hands.len() < 2 {
        return CloneSealFeatures::default();
    }
    let seals: Vec<SealFeatures> = hands.iter().map(|h| seal_features(h, aspect)).collect();
    let bundles: Vec<FingerBundle> = hands.iter().map(|h| finger_bundle(h, aspect)).collect();

    let mut best: Option<CloneSealFeatures> = None;
    for i in 0..hands.len() {
        for j in (i + 1)..hands.len() {
            let geom = pair_geometry(&seals[i], &seals[j], &bundles[i], &bundles[j]);
            let score = (seals[i].score.min(seals[j].score)
                * geom.cross
                * geom.overlap
                * geom.proximity)
                .clamp(0.0, 1.0);
            let candidate = CloneSealFeatures {
                hand_a: seals[i],
                hand_b: seals[j],
                cross: geom.cross,
                overlap: geom.overlap,
                score,
                hands: Some((i, j)),
            };
            let better = match &best {
                Some(cur) => candidate.score > cur.score,
                None => true,
            };
            if better {
                best = Some(candidate);
            }
        }
    }
    best.unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct CloneSealUpdate {
    /// Exponential moving average of the two-hand clone-seal score (like `SealUpdate.score`).
    pub score: f32,
    /// Raw clone-seal score on this frame.
    pub raw_score: f32,
    /// Hold progress 0..1 (1 while latched and still sealing).
    pub progress: f32,
    /// True when the raw score is above the gate on this frame.
    pub sealing: bool,
    /// Edge event: fires once per hold after `hold_seconds` is reached.
    pub triggered: bool,
    /// Best hand pair on this frame (only while `sealing`).
    pub hands: Option<(usize, usize)>,
}

/// Hysteresis tracker for the two-hand clone seal; mirrors `SealTracker`.
#[derive(Clone, Debug)]
pub struct CloneSealTracker {
    pub cfg: SealConfig,
    hold_t: f32,
    release_t: f32,
    latched: bool,
    score_ema: f32,
}

impl Default for CloneSealTracker {
    fn default() -> Self {
        Self::new(SealConfig::default())
    }
}

impl CloneSealTracker {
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
    pub fn update(&mut self, hands: &[Hand], aspect: f32, dt: f32) -> CloneSealUpdate {
        let dt = dt.clamp(0.0, 0.25);
        let feats = clone_seal_features(hands, aspect);
        let raw = feats.score;

        // Hysteresis: a latched clone seal keeps counting while the score stays above 80% of
        // the gate.
        let gate = if self.latched { self.cfg.gate * 0.8 } else { self.cfg.gate };
        let sealing = raw >= gate && feats.hands.is_some();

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

        CloneSealUpdate {
            score: self.score_ema.clamp(0.0, 1.0),
            raw_score: raw,
            progress,
            sealing,
            triggered,
            hands: if sealing { feats.hands } else { None },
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

    const TEST_ASPECT: f32 = 4.0 / 3.0;

    fn frame_center(aspect: f32) -> [f32; 2] {
        [0.5 * aspect, 0.5]
    }

    /// Scale and rotate the synthetic hand around its extended-finger bundle midpoint (in
    /// isotropic coordinates, `rot_deg` relative to the base upward pose), then place that
    /// midpoint at `mid_target`. The result is stored as normalized landmarks for `aspect`.
    fn place_hand_rot(
        base: &Hand,
        aspect: f32,
        scale: f32,
        rot_deg: f32,
        mid_target: [f32; 2],
    ) -> Hand {
        let mut src = [[0.0f32; 2]; NUM_LANDMARKS];
        for (i, slot) in src.iter_mut().enumerate() {
            *slot = base.point(i, 1.0);
        }
        let mcp_mid = [(src[5][0] + src[9][0]) * 0.5, (src[5][1] + src[9][1]) * 0.5];
        let tip_mid = [(src[8][0] + src[12][0]) * 0.5, (src[8][1] + src[12][1]) * 0.5];
        let mid = [(mcp_mid[0] + tip_mid[0]) * 0.5, (mcp_mid[1] + tip_mid[1]) * 0.5];
        let rad = rot_deg.to_radians();
        let (s, c) = (rad.sin(), rad.cos());
        let mut out = base.clone();
        for i in 0..NUM_LANDMARKS {
            let dx = (src[i][0] - mid[0]) * scale;
            let dy = (src[i][1] - mid[1]) * scale;
            let x = mid_target[0] + c * dx - s * dy;
            let y = mid_target[1] + s * dx + c * dy;
            out.landmarks[i] = Landmark { x: x / aspect, y, z: 0.0 };
        }
        out
    }

    /// Mirror a hand left-to-right across the frame center.
    fn mirror_hand(h: &Hand) -> Hand {
        let mut out = h.clone();
        for lm in &mut out.landmarks {
            lm.x = 1.0 - lm.x;
        }
        out
    }

    /// Two seal hands rotated 90 degrees apart with their finger-bundle midpoints coinciding.
    fn crossed_pair(aspect: f32, scale: f32, center: [f32; 2]) -> (Hand, Hand) {
        let base = synthetic_hand("seal");
        let a = place_hand_rot(&base, aspect, scale, 80.0, center);
        let b = place_hand_rot(&base, aspect, scale, -10.0, center);
        (a, b)
    }

    #[test]
    fn clone_seal_crossed_pair_scores_high_and_is_invariant() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let (a, b) = crossed_pair(aspect, 1.0, center);
        let f = clone_seal_features(&[a.clone(), b.clone()], aspect);
        assert!(f.score > 0.75, "crossed seal score {}: {f:?}", f.score);
        assert_eq!(f.hands, Some((0, 1)));
        assert!(f.cross > 0.98, "cross {}", f.cross);
        assert!(f.overlap > 0.95, "overlap {}", f.overlap);
        assert!(f.hand_a.score > 0.85 && f.hand_b.score > 0.85, "per-hand scores {:?}", f);

        // Swapping the hands preserves the score and mirrors hand_a/hand_b.
        let swapped = clone_seal_features(&[b.clone(), a.clone()], aspect);
        assert_eq!(swapped.hands, Some((0, 1)));
        assert!((swapped.score - f.score).abs() < 1e-4, "{} vs {}", swapped.score, f.score);
        assert!((swapped.hand_a.score - f.hand_b.score).abs() < 1e-4);
        assert!((swapped.hand_b.score - f.hand_a.score).abs() < 1e-4);

        // Mirroring the frame preserves the score.
        let mirrored = clone_seal_features(&[mirror_hand(&a), mirror_hand(&b)], aspect);
        assert!(mirrored.score > 0.75, "mirrored score {}", mirrored.score);
        assert!((mirrored.score - f.score).abs() < 1e-3, "mirror {} vs {}", mirrored.score, f.score);

        // Crossed the other way around (relative angle sign flipped).
        let base = synthetic_hand("seal");
        let c = place_hand_rot(&base, aspect, 1.0, -10.0, center);
        let d = place_hand_rot(&base, aspect, 1.0, 80.0, center);
        let flipped = clone_seal_features(&[c, d], aspect);
        assert!(flipped.score > 0.75, "flipped crossed score {}", flipped.score);

        // Whole pose rotated by ~120 degrees and moved to another part of the frame.
        let center2 = [0.4 * aspect, 0.6];
        let e = place_hand_rot(&base, aspect, 1.0, 200.0, center2);
        let g = place_hand_rot(&base, aspect, 1.0, 110.0, center2);
        let rotated = clone_seal_features(&[e, g], aspect);
        assert!(rotated.score > 0.75, "rotated crossed score {}", rotated.score);

        // Different scales and positions preserve the score.
        for (scale, pos) in [(0.55, [0.3 * aspect, 0.62]), (1.15, [0.45 * aspect, 0.42])] {
            let (a2, b2) = crossed_pair(aspect, scale, pos);
            let fs = clone_seal_features(&[a2, b2], aspect);
            assert!(fs.score > 0.75, "scale {scale} score {}", fs.score);
            assert!((fs.score - f.score).abs() < 0.05, "scale {scale}: {} vs {}", fs.score, f.score);
        }

        // The same isotropic layout at a different aspect ratio scores the same.
        let (a3, b3) = crossed_pair(1.0, 1.0, frame_center(1.0));
        let fsq = clone_seal_features(&[a3, b3], 1.0);
        assert!((fsq.score - f.score).abs() < 1e-3, "aspect 1: {} vs {}", fsq.score, f.score);
    }

    #[test]
    fn clone_seal_needs_two_sealing_hands() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let empty = clone_seal_features(&[], aspect);
        assert_eq!(empty.score, 0.0);
        assert!(empty.hands.is_none());

        let (a, _) = crossed_pair(aspect, 1.0, center);
        let single = clone_seal_features(&[a], aspect);
        assert_eq!(single.score, 0.0);
        assert!(single.hands.is_none());
        assert_eq!(single.cross, 0.0);
        assert_eq!(single.overlap, 0.0);
    }

    #[test]
    fn clone_seal_parallel_hands_score_low() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let base = synthetic_hand("seal");
        let left = place_hand_rot(&base, aspect, 1.0, 0.0, [center[0] - 0.09, center[1]]);
        let right = place_hand_rot(&base, aspect, 1.0, 0.0, [center[0] + 0.09, center[1]]);
        let parallel = clone_seal_features(&[left, right], aspect);
        assert_eq!(parallel.hands, Some((0, 1)));
        assert!(parallel.cross < 0.1, "parallel cross {}", parallel.cross);
        assert!(parallel.score < 0.25, "parallel score {}", parallel.score);

        // Anti-parallel (180 degrees) hands overlap but must not count as crossing.
        let up = place_hand_rot(&base, aspect, 1.0, 0.0, center);
        let down = place_hand_rot(&base, aspect, 1.0, 180.0, center);
        let anti = clone_seal_features(&[up, down], aspect);
        assert!(anti.cross < 0.1, "anti-parallel cross {}", anti.cross);
        assert!(anti.score < 0.25, "anti-parallel score {}", anti.score);
    }

    #[test]
    fn clone_seal_rejects_other_poses() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let base = synthetic_hand("seal");
        let a = place_hand_rot(&base, aspect, 1.0, 80.0, center);
        for pose in ["victory", "open", "point", "seal_ring_out"] {
            let b = place_hand_rot(&synthetic_hand(pose), aspect, 1.0, -10.0, center);
            let f = clone_seal_features(&[a.clone(), b], aspect);
            assert!(f.score < 0.25, "{pose} should not form the clone seal: score {}", f.score);
        }
    }

    #[test]
    fn clone_seal_far_apart_or_tiny_hands_score_low() {
        let aspect = TEST_ASPECT;
        let base = synthetic_hand("seal");
        // Crossed orientations but small hands far apart in the frame.
        let a = place_hand_rot(&base, aspect, 0.35, 80.0, [0.22 * aspect, 0.28]);
        let b = place_hand_rot(&base, aspect, 0.35, -10.0, [0.78 * aspect, 0.72]);
        let f = clone_seal_features(&[a, b], aspect);
        assert_eq!(f.hands, Some((0, 1)));
        assert!(f.score < 0.25, "far apart score {}", f.score);
        assert!(f.overlap < 0.1, "far apart overlap {}", f.overlap);

        // Crossing orientations, moderate scale, but positioned so the finger segments miss.
        let g1 = place_hand_rot(&base, aspect, 0.6, 80.0, [0.35 * aspect, 0.35]);
        let g2 = place_hand_rot(&base, aspect, 0.6, -10.0, [0.65 * aspect, 0.65]);
        let g = clone_seal_features(&[g1, g2], aspect);
        assert!(g.score < 0.25, "offset crossed score {}", g.score);
    }

    #[test]
    fn clone_seal_picks_best_pair_among_many_hands() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let (a, b) = crossed_pair(aspect, 1.0, center);
        let open = synthetic_hand("open");
        let point = synthetic_hand("point");
        let f = clone_seal_features(&[open, a, point, b], aspect);
        assert_eq!(f.hands, Some((1, 3)));
        assert!(f.score > 0.75, "best pair score {}", f.score);
    }

    #[test]
    fn clone_seal_tracker_holds_then_fires_once_and_rearms_after_release() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let (a, b) = crossed_pair(aspect, 1.0, center);
        let crossed = vec![a, b];
        let open = synthetic_hand("open");
        let released = vec![open.clone(), open.clone()];
        let mut tracker = CloneSealTracker::default();
        let dt = 1.0 / 30.0;

        let mut last = None;
        for _ in 0..9 {
            let u = tracker.update(&crossed, aspect, dt);
            assert!(!u.triggered, "should not fire before the hold time");
            assert!(u.sealing);
            assert_eq!(u.hands, Some((0, 1)));
            last = Some(u);
        }
        let p = last.unwrap().progress;
        assert!(p > 0.8 && p < 1.0, "progress after 0.30s of a 0.35s hold: {p}");

        let mut fired = 0;
        for _ in 0..20 {
            if tracker.update(&crossed, aspect, dt).triggered {
                fired += 1;
            }
        }
        assert_eq!(fired, 1, "holding fires once, not every frame");
        assert!(tracker.is_latched());

        for _ in 0..10 {
            let u = tracker.update(&released, aspect, dt);
            assert!(!u.triggered);
            assert!(u.hands.is_none());
        }
        assert!(!tracker.is_latched());

        let mut fired = 0;
        for _ in 0..20 {
            if tracker.update(&crossed, aspect, dt).triggered {
                fired += 1;
            }
        }
        assert_eq!(fired, 1, "a fresh hold fires again");
    }

    #[test]
    fn clone_seal_tracker_ignores_brief_flicker_and_decays_progress() {
        let aspect = TEST_ASPECT;
        let center = frame_center(aspect);
        let (a, b) = crossed_pair(aspect, 1.0, center);
        let crossed = vec![a, b];
        let open = synthetic_hand("open");
        let released = vec![open.clone(), open.clone()];
        let mut tracker = CloneSealTracker::default();
        let dt = 1.0 / 30.0;

        for _ in 0..5 {
            tracker.update(&crossed, aspect, dt);
        }
        let u = tracker.update(&released, aspect, dt);
        assert!(!u.triggered);
        let mut fired = false;
        for _ in 0..14 {
            let u = tracker.update(&crossed, aspect, dt);
            fired |= u.triggered;
        }
        assert!(fired, "a single-frame flicker should not lose the hold");

        for _ in 0..30 {
            tracker.update(&released, aspect, dt);
        }
        assert_eq!(tracker.update(&released, aspect, dt).progress, 0.0);

        tracker.reset();
        assert!(!tracker.is_latched());
        assert_eq!(tracker.update(&released, aspect, dt).score, 0.0);
    }
}
