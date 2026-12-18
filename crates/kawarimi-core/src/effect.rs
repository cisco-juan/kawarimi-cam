//! The substitution-jutsu effect ("Kawarimi no Jutsu"): the person is replaced by the clean
//! background plate and a cel-shaded wooden log pops in with anime poof clouds, impact rays,
//! leaves, a shockwave and a flash; then the log vanishes in a second poof cloud and the live
//! person returns.
//!
//! All motion is analytic in `t` (no per-frame particle state), so frames are deterministic and
//! easy to snapshot in tests.

use crate::draw::{ease_out_back, hash2, mix_rgb, Canvas};
use crate::frame::{smoothstep, Mask, RgbFrame};
use crate::gesture::{seal_features, CloneSealUpdate, SealUpdate};
use crate::hand::{Hand, FINGERTIPS, HAND_CONNECTIONS};
use crate::sprites::{SubstitutionKind, SubstitutionSprite};

pub const FX_DURATION: f32 = 2.45;
/// Time before the end when the log puffs out and the person fades back in.
pub const FADE_OUT: f32 = 0.38;
const FADE_OUT_START: f32 = FX_DURATION - FADE_OUT;

/// Which effect timeline the compositor plays when `KawarimiEffect::active` is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectMode {
    /// Classic substitution: log (or selected object) replaces the person.
    Substitution,
    /// Shadow clones: cutouts of the person fill the screen, then burst into smoke.
    ShadowClones,
}

// Clone-effect timeline markers shared with the renderer in `clones`.
pub(crate) const CLONE_REVEAL_START: f32 = 2.96;
pub(crate) const CLONE_REVEAL_END: f32 = 3.36;
pub(crate) const CLONE_BURST_START: f32 = 2.72;
pub(crate) const CLONE_BURST_SHOCK_LEN: f32 = 0.42;
pub(crate) const CLONE_BURST_FLASH_LEN: f32 = 0.22;

#[derive(Clone, Debug)]
pub struct KawarimiEffect {
    pub active: bool,
    pub t: f32,
    pub duration: f32,
    /// Normalized (x/W, y/H) base center of the log.
    pub anchor: [f32; 2],
    /// Sprite height as a fraction of frame height.
    pub log_height: f32,
    pub seed: u32,
    /// Which substitution object pops in (defaults to the classic log).
    pub kind: SubstitutionKind,
    /// Active effect timeline (substitution by default; clones set their own trigger).
    pub mode: EffectMode,
}

impl KawarimiEffect {
    /// Duration of the shadow-clones effect.
    pub const CLONE_FX_DURATION: f32 = 3.6;
}

impl Default for KawarimiEffect {
    fn default() -> Self {
        Self::new()
    }
}

impl KawarimiEffect {
    pub fn new() -> Self {
        Self {
            active: false,
            t: 0.0,
            duration: FX_DURATION,
            anchor: [0.5, 0.9],
            log_height: 0.55,
            seed: 1,
            kind: SubstitutionKind::Log,
            mode: EffectMode::Substitution,
        }
    }

    /// Select the substitution object used by the next trigger (persists across triggers).
    pub fn set_kind(&mut self, kind: SubstitutionKind) {
        self.kind = kind;
    }

    /// Builder-style kind selection.
    pub fn with_kind(mut self, kind: SubstitutionKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn trigger(&mut self, anchor: [f32; 2], log_height: f32, seed: u32) {
        self.active = true;
        self.t = 0.0;
        self.duration = FX_DURATION;
        self.mode = EffectMode::Substitution;
        self.anchor = [anchor[0].clamp(0.08, 0.92), anchor[1].clamp(0.35, 0.98)];
        self.log_height = log_height.clamp(0.25, 0.85);
        self.seed = seed;
    }

    /// Trigger anchored on the person found in `mask`.
    pub fn trigger_for_mask(&mut self, mask: &Mask, seed: u32) {
        let h = mask.height.max(1) as f32;
        let w = mask.width.max(1) as f32;
        if let Some(bb) = mask.bbox(0.5) {
            let person_h = bb.height() / h;
            let log_h = (person_h * 0.68).clamp(0.32, 0.82);
            let ax = (bb.center()[0] / w).clamp(0.12, 0.88);
            // The base sits near the bottom of the person, kept a little above the frame edge.
            let ay = ((bb.y1 - h * 0.015) / h).clamp(0.35, 0.975);
            self.trigger([ax, ay], log_h, seed);
        } else {
            self.trigger([0.5, 0.92], 0.55, seed);
        }
    }

    /// Trigger the shadow-clones effect, anchored on the person's center in `mask`.
    pub fn trigger_clones(&mut self, mask: &Mask, seed: u32) {
        let h = mask.height.max(1) as f32;
        let w = mask.width.max(1) as f32;
        let (anchor, log_height) = if let Some(bb) = mask.bbox(0.5) {
            let person_h = bb.height() / h;
            let log_h = (person_h * 0.68).clamp(0.32, 0.82);
            let ax = (bb.center()[0] / w).clamp(0.08, 0.92);
            let ay = (bb.center()[1] / h).clamp(0.08, 0.92);
            ([ax, ay], log_h)
        } else {
            ([0.5, 0.5], 0.55)
        };
        self.active = true;
        self.t = 0.0;
        self.duration = Self::CLONE_FX_DURATION;
        self.mode = EffectMode::ShadowClones;
        self.anchor = anchor;
        self.log_height = log_height;
        self.seed = seed;
    }

    /// True when the effect is in shadow-clone mode.
    pub fn is_clones(&self) -> bool {
        self.mode == EffectMode::ShadowClones
    }

    /// Advance the effect; returns true while it is (or just was) active.
    pub fn update(&mut self, dt: f32) -> bool {
        if !self.active {
            return false;
        }
        self.t += dt.max(0.0);
        if self.t >= self.duration {
            self.active = false;
            self.t = 0.0;
        }
        self.active
    }

    /// Fraction of the person replaced by the background (0 = live, 1 = hidden).
    pub fn cover(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.mode == EffectMode::ShadowClones {
            // The plate replaces the live person from the start and hands back to the live
            // frame once the final smoke burst has faded.
            let in_ = smoothstep(0.0, 0.10, self.t);
            let out = 1.0 - smoothstep(CLONE_REVEAL_START, CLONE_REVEAL_END, self.t);
            return in_ * out;
        }
        let in_ = smoothstep(0.0, 0.10, self.t);
        let out = 1.0 - smoothstep(FADE_OUT_START + 0.06, self.duration - 0.02, self.t);
        in_ * out
    }

    pub fn log_alpha(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.mode == EffectMode::ShadowClones {
            // Global visibility of the clone army: fades out quickly when the big smoke hits.
            let enter = smoothstep(0.03, 0.14, self.t);
            let leave = 1.0 - smoothstep(2.80, 3.04, self.t);
            return enter * leave;
        }
        let appear = smoothstep(0.01, 0.12, self.t);
        let leave = 1.0 - smoothstep(FADE_OUT_START, FADE_OUT_START + 0.11, self.t);
        appear * leave
    }

    pub fn log_scale(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        // Springy overshoot pop-in.
        let u = ((self.t - 0.01) / 0.26).clamp(0.0, 1.0);
        let pop = ease_out_back(u, 2.6);
        let exit = 1.0 + 0.14 * smoothstep(FADE_OUT_START, FADE_OUT_START + 0.11, self.t);
        pop * exit
    }

    pub fn log_rotation(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        let wobble = 0.07 * (self.t * 11.0).sin() * (-self.t * 3.4).exp();
        let tilt = -0.045;
        tilt + wobble
    }

    /// Pixel offset of the camera shake for frame height `h`.
    pub fn shake_px(&self, h: f32) -> [f32; 2] {
        if !self.active {
            return [0.0, 0.0];
        }
        let scale = h / 480.0;
        let p = (self.seed % 97) as f32 * 0.61;
        if self.mode == EffectMode::ShadowClones {
            let mut amp = 0.0f32;
            // Short intro shake.
            if self.t <= 0.5 {
                amp += 8.5 * scale * (-self.t * 12.0).exp() * smoothstep(0.0, 0.02, self.t);
            }
            // Stronger jolt when the big smoke burst blows the clones away.
            let bt = self.t - CLONE_BURST_START;
            if bt > 0.0 && bt < CLONE_BURST_SHOCK_LEN {
                amp += 12.0 * scale * (-bt * 13.0).exp() * smoothstep(0.0, 0.03, bt);
            }
            return [amp * (self.t * 82.0 + p).sin(), amp * (self.t * 71.0 + p * 1.7).cos()];
        }
        if self.t > 0.5 {
            return [0.0, 0.0];
        }
        let amp = 8.5 * scale * (-self.t * 12.0).exp() * smoothstep(0.0, 0.02, self.t);
        [amp * (self.t * 82.0 + p).sin(), amp * (self.t * 71.0 + p * 1.7).cos()]
    }

    /// 0..1 white flash right at the trigger instant (plus a burst flash for clones).
    pub fn flash_alpha(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.mode == EffectMode::ShadowClones {
            let initial = if self.t <= 0.14 {
                let u = (self.t / 0.14).clamp(0.0, 1.0);
                (1.0 - u).powi(2) * 0.58
            } else {
                0.0
            };
            let bt = self.t - CLONE_BURST_START;
            let burst = if bt >= 0.0 && bt <= CLONE_BURST_FLASH_LEN {
                let u = (bt / CLONE_BURST_FLASH_LEN).clamp(0.0, 1.0);
                (1.0 - u).powi(2) * 0.50
            } else {
                0.0
            };
            return initial.max(burst);
        }
        if self.t > 0.14 {
            return 0.0;
        }
        let u = (self.t / 0.14).clamp(0.0, 1.0);
        (1.0 - u).powi(2) * 0.58
    }
}

// ---------------------------------------------------------------------------------------------
// Analytic particles: cel-shaded poof clouds + leaves
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Cloud {
    spawn: f32,
    /// Direction from the log base in screen space (0 = right, -PI/2 = up).
    angle: f32,
    dist0: f32,
    dist1: f32,
    /// Cloud radius relative to the log height.
    radius: f32,
    life: f32,
    spin: f32,
    seed: u32,
    front: bool,
}

#[derive(Clone, Copy, Debug)]
struct Leaf {
    spawn: f32,
    angle: f32,
    speed: f32,
    spin: f32,
    rx: f32,
    ry: f32,
    life: f32,
    hue: f32,
}

struct Burst {
    clouds: Vec<Cloud>,
    leaves: Vec<Leaf>,
}

fn make_burst(seed: u32, t0: f32, pairs: usize, life_scale: f32, size_scale: f32) -> Burst {
    let base = seed.wrapping_mul(31);
    let salt = (t0 * 100.0) as i32 * 13 + 7;
    let mut clouds = Vec::with_capacity(pairs * 2);
    for tier in 0..pairs {
        let elev_base = 0.82 - 0.40 * tier as f32;
        for side in [-1.0f32, 1.0f32] {
            let i = clouds.len() as u32;
            let h = |k: u32| hash2(base.wrapping_add(i.wrapping_mul(17)).wrapping_add(k) as i32, salt);
            let elev = (elev_base + (h(1) - 0.5) * 0.24).max(0.02);
            // Right side: angle -elev (up-right). Left side: PI + elev (up-left).
            let angle = if side > 0.0 { -elev } else { std::f32::consts::PI + elev };
            clouds.push(Cloud {
                spawn: t0 + h(2) * 0.06,
                angle,
                dist0: 0.13 + 0.05 * h(3),
                dist1: (0.46 + 0.16 * h(4) + 0.04 * tier as f32) * size_scale,
                radius: (0.235 + 0.085 * h(5)) * size_scale,
                life: (0.62 + 0.20 * h(6)) * life_scale,
                spin: (h(7) - 0.5) * 0.7,
                seed: seed.wrapping_mul(131).wrapping_add(i.wrapping_mul(977)),
                // Only the lowest pair puffs in front of the log base; upper clouds flank it.
                front: tier + 1 >= pairs,
            });
        }
    }
    let mut leaves = Vec::with_capacity(6);
    for i in 0..6u32 {
        let h = |k: u32| hash2(base.wrapping_mul(53).wrapping_add(i.wrapping_mul(29)).wrapping_add(k) as i32, salt * 7 + 3);
        leaves.push(Leaf {
            spawn: t0 + 0.03 + h(1) * 0.08,
            angle: -std::f32::consts::FRAC_PI_2 + (h(2) * 2.0 - 1.0) * 1.45,
            speed: (105.0 + 120.0 * h(3)) * (0.8 + 0.2 * size_scale),
            spin: (h(4) * 2.0 - 1.0) * 9.0,
            rx: (0.024 + 0.012 * h(5)) * (0.85 + 0.15 * size_scale),
            ry: (0.011 + 0.005 * h(6)) * (0.85 + 0.15 * size_scale),
            life: 0.62 + 0.4 * h(7),
            hue: h(8),
        });
    }
    Burst { clouds, leaves }
}

// ---------------------------------------------------------------------------------------------
// Compositor
// ---------------------------------------------------------------------------------------------

pub struct Compositor {
    layer: Canvas,
    scratch: Vec<u8>,
    /// Built-in substitution sprite, rebuilt lazily when `KawarimiEffect::kind` changes.
    pub sprite: SubstitutionSprite,
    /// Optional user-uploaded sprite used when `KawarimiEffect::kind == Custom`.
    custom_sprite: Option<SubstitutionSprite>,
    pub show_skeleton: bool,
}

pub struct ComposeInput<'a> {
    pub frame: &'a RgbFrame,
    /// Person matte at frame resolution (already mirrored if the frame is).
    pub mask: Option<&'a Mask>,
    pub hands: &'a [Hand],
    /// Latest seal tracker output, used for skeleton colors and the progress arc.
    pub seal: Option<&'a SealUpdate>,
    /// Latest two-hand clone-seal tracker output, used to highlight both hands and draw the
    /// progress ring at the crossing of their finger bundles.
    pub clone_seal: Option<&'a CloneSealUpdate>,
    /// Complete background plate to reveal behind the person.
    pub plate: Option<&'a RgbFrame>,
    pub fx: &'a KawarimiEffect,
}

impl Compositor {
    pub fn new() -> Self {
        Self {
            layer: Canvas::new(1, 1),
            scratch: Vec::new(),
            sprite: SubstitutionSprite::build_kind(SubstitutionKind::Log),
            custom_sprite: None,
            show_skeleton: true,
        }
    }

    /// Select (and pre-build) the built-in substitution sprite to draw.
    pub fn set_kind(&mut self, kind: SubstitutionKind) {
        if self.sprite.kind != kind {
            self.sprite = SubstitutionSprite::build_kind(kind);
        }
    }

    /// Set (or clear) the uploaded custom image used when `fx.kind == Custom`.
    /// Passing `None` makes `Custom` fall back to the built-in log.
    pub fn set_custom_sprite(&mut self, sprite: Option<SubstitutionSprite>) {
        self.custom_sprite = sprite;
    }

    pub fn compose(&mut self, input: &ComposeInput, out: &mut RgbFrame) {
        let w = input.frame.width;
        let h = input.frame.height;
        if out.width != w || out.height != h {
            *out = RgbFrame::new(w, h);
        }
        out.data.copy_from_slice(&input.frame.data);
        if w == 0 || h == 0 {
            return;
        }
        if self.layer.w != w || self.layer.h != h {
            self.layer = Canvas::new(w, h);
        }

        if input.fx.active {
            if input.fx.mode == EffectMode::ShadowClones {
                crate::clones::compose_clones(input, &mut self.layer, &mut self.scratch, out);
            } else {
                self.compose_kawarimi(input, out);
            }
        } else if self.show_skeleton && !input.hands.is_empty() {
            self.draw_skeletons(input, out);
        }
    }

    fn compose_kawarimi(&mut self, input: &ComposeInput, out: &mut RgbFrame) {
        let w = input.frame.width;
        let h = input.frame.height;
        let fx = input.fx;
        let scale = h as f32 / 480.0;
        if fx.kind == SubstitutionKind::Custom {
            // Never build a procedural sprite for Custom: use the stored upload if present,
            // otherwise fall back to the built-in log (rebuilt lazily if needed).
            if self.custom_sprite.is_none() && self.sprite.kind != SubstitutionKind::Log {
                self.sprite = SubstitutionSprite::build_kind(SubstitutionKind::Log);
            }
        } else {
            self.set_kind(fx.kind);
        }

        // 1. Replace the person with the background plate using a hole-filled, softly grown
        //    matte (hair and shoulder edges blend out instead of leaving a halo).
        if let (Some(mask), Some(plate)) = (input.mask, input.plate) {
            if mask.width == w && mask.height == h && plate.width == w && plate.height == h {
                let radius = ((h as f32 / 105.0).round() as usize).clamp(3, 10);
                let matte = mask.cover_matte(radius);
                let cover = fx.cover();
                for i in 0..w * h {
                    let a = matte.data[i] * cover;
                    if a <= 0.001 {
                        continue;
                    }
                    let inv = 1.0 - a;
                    let o = i * 3;
                    for c in 0..3 {
                        let v = input.frame.data[o + c] as f32 * inv + plate.data[o + c] as f32 * a;
                        out.data[o + c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }

        // 2. Effect layer in pixel space.
        let layer = &mut self.layer;
        layer.clear();
        let ax = fx.anchor[0] * w as f32;
        let ay = fx.anchor[1] * h as f32;
        let log_px = fx.log_height * h as f32;
        let t = fx.t;

        let burst_in = make_burst(fx.seed, 0.0, 3, 1.0, 1.0);
        let burst_out = make_burst(fx.seed ^ 0x5bd1_e995, FADE_OUT_START + 0.02, 2, 0.9, 0.82);

        // Expanding shockwave rings at the trigger and at the log's exit.
        let ring_color = [1.0, 0.88, 0.56];
        for (start, max_r, width0, strength) in
            [(0.0f32, 0.50f32, 8.0f32, 0.5f32), (0.05, 0.38, 5.5, 0.3), (FADE_OUT_START + 0.04, 0.30, 5.5, 0.3)]
        {
            let u = (t - start) / 0.42;
            if u > 0.0 && u < 1.0 {
                let e = 1.0 - (1.0 - u).powi(3);
                let r = (0.05 + (max_r - 0.05) * e) * h as f32;
                let thickness = (width0 * (1.0 - u) + 1.2) * scale;
                let alpha = (1.0 - u).powi(2) * strength;
                layer.ring(ax, ay - log_px * 0.12, r, thickness, ring_color, alpha);
            }
        }

        // Back clouds (behind the log).
        for b in [&burst_in, &burst_out] {
            for c in &b.clouds {
                if !c.front {
                    draw_cloud_anim(layer, c, ax, ay, log_px, t);
                }
            }
        }

        // Impact rays behind the log while it pops in.
        if t > 0.02 && t < 0.36 {
            let u = ((t - 0.02) / 0.34).clamp(0.0, 1.0);
            let alpha = (1.0 - u).powf(1.5) * 0.85;
            let center_y = ay - log_px * 0.38;
            let n = 14;
            for i in 0..n {
                let ang = i as f32 * std::f32::consts::TAU / n as f32 + 0.19 + (i as f32 * 1.7).sin() * 0.05;
                let r0 = log_px * (0.46 + 0.30 * u);
                let len = log_px * (0.36 * (1.0 - u) + 0.05);
                let hw = (0.055 * log_px * (1.0 - u) + 1.8 * scale).max(1.2);
                layer.ray(ax, center_y, ang, r0, r0 + len, hw, [1.0, 0.94, 0.72], alpha);
            }
        }

        // Ground shadow under the log.
        let la = fx.log_alpha();
        if la > 0.01 {
            let sk = fx.log_scale();
            let sh_rx = log_px * 0.29 * sk;
            let sh_ry = log_px * 0.06 * sk;
            layer.ellipse(ax, ay + 1.0, sh_rx, sh_ry, 0.0, [0.0, 0.0, 0.0], 0.26 * la);
            layer.ellipse(ax, ay + 1.0, sh_rx * 0.72, sh_ry * 0.72, 0.0, [0.0, 0.0, 0.0], 0.24 * la);
        }

        // Substitution sprite (built-in, or the uploaded image when kind == Custom).
        if la > 0.01 {
            let sprite = if fx.kind == SubstitutionKind::Custom {
                self.custom_sprite.as_ref().unwrap_or(&self.sprite)
            } else {
                &self.sprite
            };
            let sprite_scale = (log_px / sprite.height.max(1) as f32) * fx.log_scale();
            layer.blit_transformed(&sprite.canvas, [ax, ay], sprite.anchor, sprite_scale, fx.log_rotation(), la);
        }

        // Front clouds (over the log base) + leaves.
        for b in [&burst_in, &burst_out] {
            for c in &b.clouds {
                if c.front {
                    draw_cloud_anim(layer, c, ax, ay, log_px, t);
                }
            }
            for leaf in &b.leaves {
                draw_leaf_particle(layer, leaf, ax, ay, log_px, h as f32, scale, t);
            }
        }

        // Sparkles at the trigger instant.
        for i in 0..10u32 {
            let base = fx.seed.wrapping_mul(19).wrapping_add(i.wrapping_mul(23));
            let hsh = |k: u32| hash2(base.wrapping_add(k) as i32, 911);
            let spawn = hsh(1) * 0.05;
            let age = t - spawn;
            if age <= 0.0 || age > 0.5 {
                continue;
            }
            let u = age / 0.5;
            let ang = hsh(2) * std::f32::consts::TAU;
            let dist = (0.04 + 0.26 * (1.0 - (1.0 - u).powi(2)) * (0.5 + hsh(3))) * h as f32;
            let sx = ax + ang.cos() * dist;
            let sy = ay - log_px * 0.2 + ang.sin() * dist - u * 20.0 * scale;
            let r = (2.6 * (1.0 - u) + 0.8) * scale;
            layer.circle(sx, sy, r * 2.2, [1.0, 0.75, 0.35], 0.35 * (1.0 - u));
            layer.circle(sx, sy, r, [1.0, 0.95, 0.78], 0.95 * (1.0 - u));
        }

        // Full-frame flash.
        let fa = fx.flash_alpha();
        if fa > 0.001 {
            for p in &mut layer.px {
                let inv = 1.0 - fa;
                p[0] = p[0] * inv + 1.0 * fa;
                p[1] = p[1] * inv + 0.97 * fa;
                p[2] = p[2] * inv + 0.9 * fa;
                p[3] = p[3] * inv + fa;
            }
        }

        layer.composite_over(out, 1.0);

        // 3. Camera shake in the first half second.
        let [sx, sy] = fx.shake_px(h as f32);
        let dx = sx.round() as i32;
        let dy = sy.round() as i32;
        if dx != 0 || dy != 0 {
            shift_frame(out, dx, dy, &mut self.scratch);
        }
    }

    fn draw_skeletons(&mut self, input: &ComposeInput, out: &mut RgbFrame) {
        let w = input.frame.width as f32;
        let h = input.frame.height as f32;
        let scale = (h / 480.0).clamp(0.6, 2.5);
        let layer = &mut self.layer;
        layer.clear();
        let aspect = w / h.max(1.0);

        // Two-hand clone seal: both paired hands light up amber together from the clone score,
        // and the progress ring sits at the crossing of their finger bundles.
        let clone_pair = input.clone_seal.and_then(|c| {
            let (ia, ib) = c.hands?;
            let score = c.score.max(c.raw_score);
            if score > 0.06 && ia != ib && ia < input.hands.len() && ib < input.hands.len() {
                Some((ia, ib, score))
            } else {
                None
            }
        });
        let pt_of = |hand: &Hand, i: usize| -> [f32; 2] { [hand.landmarks[i].x * w, hand.landmarks[i].y * h] };
        let crossing = clone_pair.map(|(ia, ib, _)| {
            let bundle = |hand: &Hand| -> ([f32; 2], [f32; 2]) {
                let p5 = pt_of(hand, 5);
                let p9 = pt_of(hand, 9);
                let p8 = pt_of(hand, 8);
                let p12 = pt_of(hand, 12);
                let mcp = [(p5[0] + p9[0]) * 0.5, (p5[1] + p9[1]) * 0.5];
                let tip = [(p8[0] + p12[0]) * 0.5, (p8[1] + p12[1]) * 0.5];
                (mcp, tip)
            };
            let (a0, a1) = bundle(&input.hands[ia]);
            let (b0, b1) = bundle(&input.hands[ib]);
            let r = [a1[0] - a0[0], a1[1] - a0[1]];
            let s = [b1[0] - b0[0], b1[1] - b0[1]];
            let denom = r[0] * s[1] - r[1] * s[0];
            if denom.abs() > 1e-4 {
                let qp = [b0[0] - a0[0], b0[1] - a0[1]];
                let t = (qp[0] * s[1] - qp[1] * s[0]) / denom;
                let u = (qp[0] * r[1] - qp[1] * r[0]) / denom;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    return [a0[0] + r[0] * t, a0[1] + r[1] * t];
                }
            }
            // Nearly parallel or not overlapping: midpoint between the two bundle midpoints.
            let mid_a = [(a0[0] + a1[0]) * 0.5, (a0[1] + a1[1]) * 0.5];
            let mid_b = [(b0[0] + b1[0]) * 0.5, (b0[1] + b1[1]) * 0.5];
            [(mid_a[0] + mid_b[0]) * 0.5, (mid_a[1] + mid_b[1]) * 0.5]
        });

        for (hi, hand) in input.hands.iter().enumerate() {
            let feats = seal_features(hand, aspect);
            let hand_score = input.seal.and_then(|s| s.per_hand.get(hi).copied()).unwrap_or(feats.score);
            let in_clone_pair = clone_pair.map_or(false, |(ia, ib, _)| hi == ia || hi == ib);
            let score = match clone_pair {
                Some((_, _, clone_score)) if in_clone_pair => clone_score,
                _ => hand_score,
            };
            let hot = smoothstep(0.22, 0.80, score);
            let base = [0.42, 0.92, 0.98];
            let amber = [1.0, 0.68, 0.20];
            let col = mix_rgb(base, amber, hot);
            let pt = |i: usize| -> [f32; 2] { pt_of(hand, i) };
            let is_best = !in_clone_pair
                && (input.seal.and_then(|s| s.hand) == Some(hi) || (input.seal.is_none() && feats.score > 0.0));

            // Glow pass + core pass for every bone.
            for &(a, b) in HAND_CONNECTIONS.iter() {
                let (pa, pb) = (pt(a), pt(b));
                layer.line(pa[0], pa[1], pb[0], pb[1], 9.0 * scale, col, 0.16 + 0.12 * hot);
            }
            for &(a, b) in HAND_CONNECTIONS.iter() {
                let (pa, pb) = (pt(a), pt(b));
                layer.line(pa[0], pa[1], pb[0], pb[1], 3.2 * scale, col, 0.92);
            }
            // Joints.
            for i in 0..21 {
                let p = pt(i);
                let is_tip = FINGERTIPS.contains(&i);
                if is_tip {
                    layer.circle(p[0], p[1], 8.5 * scale, col, 0.28);
                    layer.circle(p[0], p[1], 4.6 * scale, [1.0, 1.0, 1.0], 0.95);
                    layer.circle(p[0], p[1], 3.0 * scale, col, 0.9);
                } else {
                    layer.circle(p[0], p[1], 5.5 * scale, col, 0.25);
                    layer.circle(p[0], p[1], 2.8 * scale, mix_rgb(col, [1.0, 1.0, 1.0], 0.55), 0.95);
                }
            }

            // Seal progress ring around the joined index + middle fingertips.
            if is_best && score > 0.06 {
                let tip8 = pt(8);
                let tip12 = pt(12);
                let cx = (tip8[0] + tip12[0]) * 0.5;
                let cy = (tip8[1] + tip12[1]) * 0.5 - 6.0 * scale;
                let palm_px = {
                    let p0 = pt(0);
                    let p9 = pt(9);
                    ((p9[0] - p0[0]).powi(2) + (p9[1] - p0[1]).powi(2)).sqrt()
                };
                let r = (palm_px * 0.42).clamp(26.0 * scale, 68.0 * scale);
                let progress = input.seal.map(|s| s.progress).unwrap_or(0.0);
                let a0 = -std::f32::consts::FRAC_PI_2;
                layer.ring(cx, cy, r, 9.0 * scale, [0.03, 0.05, 0.08], 0.55);
                if progress > 0.002 {
                    let col2 = if progress >= 0.999 { [1.0, 0.83, 0.42] } else { amber };
                    layer.arc(cx, cy, r, 9.0 * scale, a0 - 0.02, a0 + progress * std::f32::consts::TAU + 0.02, col2, 0.55);
                    layer.arc(
                        cx,
                        cy,
                        r,
                        5.5 * scale,
                        a0,
                        a0 + progress * std::f32::consts::TAU,
                        if progress >= 0.999 { [1.0, 0.97, 0.82] } else { [1.0, 0.82, 0.38] },
                        1.0,
                    );
                }
                layer.circle(cx, cy, 3.0 * scale, [1.0, 0.95, 0.85], 0.85 * smoothstep(0.06, 0.5, score));
            }
        }

        // Clone-seal progress ring at the crossing of the two finger bundles.
        if let (Some((ia, ib, clone_score)), Some([cx, cy])) = (clone_pair, crossing) {
            let palm_of = |hand: &Hand| {
                let p0 = pt_of(hand, 0);
                let p9 = pt_of(hand, 9);
                ((p9[0] - p0[0]).powi(2) + (p9[1] - p0[1]).powi(2)).sqrt()
            };
            let palm_px = (palm_of(&input.hands[ia]) + palm_of(&input.hands[ib])) * 0.5;
            let r = (palm_px * 0.42).clamp(26.0 * scale, 68.0 * scale);
            let progress = input.clone_seal.map(|c| c.progress).unwrap_or(0.0);
            let amber = [1.0, 0.68, 0.20];
            let a0 = -std::f32::consts::FRAC_PI_2;
            layer.ring(cx, cy, r, 9.0 * scale, [0.03, 0.05, 0.08], 0.55);
            if progress > 0.002 {
                let col2 = if progress >= 0.999 { [1.0, 0.83, 0.42] } else { amber };
                layer.arc(cx, cy, r, 9.0 * scale, a0 - 0.02, a0 + progress * std::f32::consts::TAU + 0.02, col2, 0.55);
                layer.arc(
                    cx,
                    cy,
                    r,
                    5.5 * scale,
                    a0,
                    a0 + progress * std::f32::consts::TAU,
                    if progress >= 0.999 { [1.0, 0.97, 0.82] } else { [1.0, 0.82, 0.38] },
                    1.0,
                );
            }
            layer.circle(cx, cy, 3.0 * scale, [1.0, 0.95, 0.85], 0.85 * smoothstep(0.06, 0.5, clone_score));
        }
        layer.composite_over(out, 1.0);
    }
}

impl Default for Compositor {
    fn default() -> Self {
        Self::new()
    }
}

/// A puffy cel-shaded anime smoke cloud: union of lobes with a bold ink outline, flat warm-white
/// fill, hard shadow shapes on the lower-right and a clean highlight on the upper-left.
pub(crate) fn draw_cloud(layer: &mut Canvas, cx: f32, cy: f32, r: f32, rot: f32, alpha: f32, seed: u32) {
    if r <= 3.0 || alpha <= 0.01 {
        return;
    }
    const LOBES: [(f32, f32, f32); 7] = [
        (0.02, 0.0, 0.60),
        (-0.58, 0.10, 0.45),
        (-0.36, -0.42, 0.45),
        (0.16, -0.48, 0.47),
        (0.62, -0.04, 0.43),
        (0.37, 0.33, 0.45),
        (-0.22, 0.40, 0.47),
    ];
    let (s, c) = rot.sin_cos();
    let map = |lx: f32, ly: f32| -> (f32, f32) { (cx + (lx * c - ly * s) * r, cy + (lx * s + ly * c) * r) };
    let jitter = |i: usize| -> f32 { (hash2(seed as i32 + i as i32 * 13, 77) - 0.5) * 0.14 };
    let ink = [0.14, 0.11, 0.10];
    let white = [0.98, 0.965, 0.935];
    let shade = [0.80, 0.77, 0.74];
    let outline_w = (r * 0.085).clamp(2.5, 7.0);

    // 1. Ink silhouette: every lobe grown by the outline width.
    for (i, &(lx, ly, lr)) in LOBES.iter().enumerate() {
        let (px, py) = map(lx, ly);
        layer.circle(px, py, lr * (1.0 + jitter(i)) * r + outline_w, ink, alpha);
    }
    // 2. Flat warm-white fills.
    for (i, &(lx, ly, lr)) in LOBES.iter().enumerate() {
        let (px, py) = map(lx, ly);
        layer.circle(px, py, lr * (1.0 + jitter(i)) * r, white, alpha);
    }
    // 3. Cel shadow shapes on the lower-right of the lobes (clipped inside the fill by using
    //    smaller radii shifted toward the lobe center).
    for (i, &(lx, ly, lr)) in LOBES.iter().enumerate() {
        let (px, py) = map(lx + 0.07, ly + 0.11);
        let rr = lr * (1.0 + jitter(i)) * r * 0.64;
        layer.circle(px, py, rr, shade, alpha * 0.62);
        let (ix, iy) = map(lx + 0.01, ly + 0.02);
        layer.circle(ix, iy, rr * 0.72, white, alpha * 0.95);
    }
    // 4. Soft highlight bar on the upper-left.
    let (hx, hy) = map(-0.22, -0.34);
    layer.ellipse(hx, hy, r * 0.25, r * 0.12, rot - 0.55, [1.0, 1.0, 1.0], alpha * 0.9);
}

fn draw_cloud_anim(layer: &mut Canvas, c: &Cloud, ax: f32, ay: f32, log_px: f32, t: f32) {
    let age = t - c.spawn;
    if age <= 0.0 || age >= c.life {
        return;
    }
    let u = age / c.life;
    // Quick puff-out with a springy overshoot, drifting outward and slightly up.
    let ease = 1.0 - (1.0 - u).powf(2.2);
    let pop = ease_out_back((age / 0.20).clamp(0.0, 1.0), 1.7);
    let dist = (c.dist0 + (c.dist1 - c.dist0) * ease) * log_px;
    let cx = ax + c.angle.cos() * dist;
    let cy = ay - log_px * 0.12 + c.angle.sin() * dist * 0.86 - 0.05 * log_px * ease;
    let radius = c.radius * log_px * pop * (0.70 + 0.36 * ease);
    let alpha = smoothstep(0.0, 0.06, u) * (1.0 - smoothstep(0.72, 0.99, u));
    let rot = c.spin * age * 0.35;
    draw_cloud(layer, cx, cy, radius, rot, alpha, c.seed);
}

fn draw_leaf_particle(layer: &mut Canvas, leaf: &Leaf, ax: f32, ay: f32, log_px: f32, h: f32, scale: f32, t: f32) {
    let age = t - leaf.spawn;
    if age <= 0.0 || age >= leaf.life {
        return;
    }
    let u = age / leaf.life;
    let speed = leaf.speed * scale;
    let g = 250.0 * scale;
    let x = ax + leaf.angle.cos() * speed * age * (1.0 - 0.25 * u);
    let y = ay - log_px * 0.16 + leaf.angle.sin() * speed * age + 0.5 * g * age * age;
    let rot = leaf.spin * age + leaf.angle;
    let (s, co) = rot.sin_cos();
    let (px, py) = (-s, co);
    let rx = leaf.rx * h;
    let ry = leaf.ry * h;
    let alpha = (1.0 - smoothstep(0.68, 1.0, u)).min(1.0);
    let dark = [0.24, 0.45, 0.18];
    let mid = if leaf.hue > 0.45 { [0.30, 0.68, 0.27] } else { [0.80, 0.56, 0.20] };
    let light = if leaf.hue > 0.45 { [0.62, 0.86, 0.42] } else { [0.95, 0.78, 0.42] };
    let ink = [0.11, 0.08, 0.06];
    // Ink outline, dark base, mid tone and light highlight band.
    layer.ellipse(x, y, rx + 2.6 * scale, ry + 2.6 * scale, rot, ink, alpha);
    layer.ellipse(x, y, rx, ry, rot, dark, alpha);
    layer.ellipse(x - px * ry * 0.16 - co * rx * 0.04, y - py * ry * 0.16 - s * rx * 0.04, rx * 0.90, ry * 0.74, rot, mid, alpha);
    layer.ellipse(x - px * ry * 0.34 - co * rx * 0.14, y - py * ry * 0.34 - s * rx * 0.14, rx * 0.58, ry * 0.32, rot, light, alpha * 0.95);
    layer.line(x - co * rx * 0.85, y - s * rx * 0.85, x + co * rx * 0.75, y + s * rx * 0.75, 1.6, light, alpha * 0.8);
}

pub(crate) fn shift_frame(frame: &mut RgbFrame, dx: i32, dy: i32, scratch: &mut Vec<u8>) {
    let w = frame.width as i32;
    let h = frame.height as i32;
    if w <= 0 || h <= 0 {
        return;
    }
    scratch.clear();
    scratch.extend_from_slice(&frame.data);
    let src = scratch;
    for y in 0..h {
        let sy = (y - dy).clamp(0, h - 1);
        for x in 0..w {
            let sx = (x - dx).clamp(0, w - 1);
            let di = ((y * w + x) * 3) as usize;
            let si = ((sy * w + sx) * 3) as usize;
            frame.data[di..di + 3].copy_from_slice(&src[si..si + 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(w: usize, h: usize) -> (RgbFrame, RgbFrame, Mask) {
        let live = RgbFrame::filled(w, h, [30, 60, 120]); // "background" blue
        let mut person = RgbFrame::new(w, h);
        let mut mask = Mask::new(w, h);
        person.data.copy_from_slice(&live.data);
        // Person: a vertical block in the middle.
        for y in h / 5..h * 9 / 10 {
            for x in w / 3..w * 2 / 3 {
                person.set(x, y, [230, 90, 60]);
                mask.set(x, y, 1.0);
            }
        }
        // Plate: warm beige room.
        let plate = RgbFrame::filled(w, h, [210, 180, 140]);
        (person, plate, mask)
    }

    #[test]
    fn cover_and_log_alpha_follow_the_timeline() {
        let mut fx = KawarimiEffect::new();
        assert_eq!(fx.cover(), 0.0);
        fx.trigger([0.5, 0.9], 0.5, 7);
        assert!(fx.active);
        assert_eq!(fx.cover(), 0.0);
        fx.t = 0.2;
        assert_eq!(fx.cover(), 1.0);
        assert!(fx.log_alpha() > 0.99);
        assert!(fx.log_scale() > 0.98);
        fx.t = FADE_OUT_START + 0.05;
        assert!(fx.cover() > 0.99, "person is still hidden while the log starts to leave");
        fx.t = FADE_OUT_START + 0.15;
        assert!(fx.log_alpha() < 0.05, "log leaves before the person returns");
        assert!(fx.cover() > 0.5, "person still mostly hidden mid fade-out: {}", fx.cover());
        fx.t = FX_DURATION - 0.01;
        assert!(fx.cover() < 0.2, "person fades back in");
        // Update past the end deactivates and resets.
        fx.t = FX_DURATION - 0.02;
        assert!(!fx.update(0.1));
        assert!(!fx.active);
        assert_eq!(fx.cover(), 0.0);
    }

    #[test]
    fn effect_kind_defaults_to_log_and_compositor_renders_the_selected_kind() {
        let fx = KawarimiEffect::new();
        assert_eq!(fx.kind, SubstitutionKind::Log);
        assert_eq!(KawarimiEffect::new().with_kind(SubstitutionKind::Rock).kind, SubstitutionKind::Rock);

        let (live, plate, mask) = scene(160, 120);
        let mut log_fx = KawarimiEffect::new();
        log_fx.trigger([0.5, 0.9], 0.62, 13);
        log_fx.t = 0.6;
        let mut barrel_fx = log_fx.clone();
        barrel_fx.set_kind(SubstitutionKind::Barrel);
        barrel_fx.trigger([0.5, 0.9], 0.62, 13);
        barrel_fx.t = 0.6;
        assert_eq!(barrel_fx.kind, SubstitutionKind::Barrel, "trigger keeps the selected kind");

        let mut comp = Compositor::new();
        assert_eq!(comp.sprite.kind, SubstitutionKind::Log);
        let mut out_log = RgbFrame::new(160, 120);
        let mut out_barrel = RgbFrame::new(160, 120);
        let in_log = ComposeInput { frame: &live, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&plate), fx: &log_fx };
        comp.compose(&in_log, &mut out_log);
        assert_eq!(comp.sprite.kind, SubstitutionKind::Log);
        let in_barrel = ComposeInput { frame: &live, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&plate), fx: &barrel_fx };
        comp.compose(&in_barrel, &mut out_barrel);
        assert_eq!(comp.sprite.kind, SubstitutionKind::Barrel, "compositor follows fx.kind");
        let diff = out_log.data.iter().zip(out_barrel.data.iter()).filter(|(a, b)| a != b).count();
        assert!(diff > 200, "log and barrel renders should differ around the sprite: {diff} differing bytes");
    }

    #[test]
    fn trigger_for_mask_places_the_log_on_the_person() {
        let (_, _, mask) = scene(160, 120);
        let mut fx = KawarimiEffect::new();
        fx.trigger_for_mask(&mask, 3);
        assert!(fx.active);
        assert!((fx.anchor[0] - 0.5).abs() < 0.02, "anchor x centered on the person: {:?}", fx.anchor);
        assert!(fx.anchor[1] > 0.85, "anchor near the person's base: {:?}", fx.anchor);
        assert!(fx.log_height > 0.3 && fx.log_height < 0.85, "log height {}", fx.log_height);
        // Empty mask falls back to a centered anchor.
        let empty = Mask::new(160, 120);
        fx.trigger_for_mask(&empty, 4);
        assert_eq!(fx.anchor, [0.5, 0.92]);
    }

    #[test]
    fn compositor_replaces_the_person_then_restores_the_live_frame() {
        let (live, plate, mask) = scene(160, 120);
        let mut comp = Compositor::new();
        let mut out = RgbFrame::new(160, 120);
        let mut fx = KawarimiEffect::new();
        fx.trigger_for_mask(&mask, 11);
        fx.t = 0.55; // steady hold: no flash, no shake

        let input = ComposeInput { frame: &live, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&plate), fx: &fx };
        comp.compose(&input, &mut out);

        // Where the person was (above the log, where any smoke is almost gone), the output
        // reveals the background plate instead of the live person.
        let revealed = out.get(80, 28);
        let d_plate = (revealed[0] as i32 - 210).abs() + (revealed[1] as i32 - 180).abs() + (revealed[2] as i32 - 140).abs();
        assert!(d_plate < 60, "person area should reveal the plate, got {revealed:?}");
        assert!(revealed[1] > 150 && revealed[2] > 110, "revealed background should be beige, got {revealed:?}");
        // Untouched background stays the live frame.
        assert_eq!(out.get(4, 4), [30, 60, 120]);
        // The log itself is drawn near the anchor: some pixel around the anchor is not plate nor live.
        let anchor_px = (fx.anchor[0] * 160.0) as usize;
        let anchor_py = (fx.anchor[1] * 120.0) as usize;
        let mut log_pixels = 0;
        for y in anchor_py.saturating_sub(40)..anchor_py.min(119) {
            for x in anchor_px.saturating_sub(22)..(anchor_px + 22).min(160) {
                let p = out.get(x, y);
                if p != [210, 180, 140] && p != [30, 60, 120] {
                    log_pixels += 1;
                }
            }
        }
        assert!(log_pixels > 80, "log sprite + clouds should paint pixels around the anchor: {log_pixels}");

        // Once the effect finishes the live frame is restored untouched.
        while fx.update(0.05) {}
        let input = ComposeInput { frame: &live, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&plate), fx: &fx };
        comp.compose(&input, &mut out);
        assert_eq!(out.get(80, 70), [230, 90, 60], "live person returns after the effect");
        assert_eq!(out.data, live.data);
    }

    #[test]
    fn compositor_without_plate_keeps_the_frame_and_still_draws_the_log() {
        let (live, _, mask) = scene(160, 120);
        let mut comp = Compositor::new();
        let mut out = RgbFrame::new(160, 120);
        let mut fx = KawarimiEffect::new();
        fx.trigger([0.5, 0.9], 0.6, 5);
        fx.t = 0.6;
        let input = ComposeInput { frame: &live, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: None, fx: &fx };
        comp.compose(&input, &mut out);
        assert_eq!(out.get(55, 26), [230, 90, 60], "without a plate the person pixels stay");
        let anchor_px = 80usize;
        let anchor_py = (0.9 * 120.0) as usize;
        let p = out.get(anchor_px, anchor_py - 20);
        assert_ne!(p, [230, 90, 60], "log still painted");
    }

    #[test]
    fn flash_and_shake_decay_quickly() {
        let mut fx = KawarimiEffect::new();
        fx.trigger([0.5, 0.9], 0.5, 9);
        fx.t = 0.0;
        assert!(fx.flash_alpha() > 0.4);
        fx.t = 0.14;
        assert_eq!(fx.flash_alpha(), 0.0);
        fx.t = 0.01;
        let s = fx.shake_px(480.0);
        assert!(s[0].abs() + s[1].abs() > 0.0);
        fx.t = 0.6;
        assert_eq!(fx.shake_px(480.0), [0.0, 0.0]);
    }

    #[test]
    fn poof_cloud_has_ink_outline_and_white_core() {
        // At the burst, a cloud is drawn with dark ink outline pixels and warm-white fill pixels
        // around the anchor.
        let mut layer = Canvas::new(200, 200);
        let mut burst = make_burst(7, 0.0, 3, 1.0, 1.0);
        for c in &mut burst.clouds {
            c.spawn = 0.0;
            c.life = 1.0;
        }
        for c in &burst.clouds {
            draw_cloud_anim(&mut layer, c, 100.0, 150.0, 100.0, 0.25);
        }
        let mut ink = 0;
        let mut white = 0;
        for p in &layer.px {
            if p[3] > 0.5 {
                if p[0] < 0.2 && p[1] < 0.2 {
                    ink += 1;
                } else if p[0] > 0.85 && p[1] > 0.85 {
                    white += 1;
                }
            }
        }
        assert!(ink > 100, "clouds should have a visible ink outline ({ink} dark px)");
        assert!(white > 300, "clouds should have a visible white fill ({white} light px)");
    }

    #[test]
    fn compositor_uses_custom_sprite_for_custom_kind_and_falls_back_to_log() {
        let (live, plate, mask) = scene(160, 120);
        // 64x64 opaque bright-green upload.
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[20, 220, 50, 255]);
        }
        let custom = SubstitutionSprite::from_image_rgba(64, 64, &rgba).unwrap();
        assert_eq!(custom.kind, SubstitutionKind::Custom);

        let mut fx = KawarimiEffect::new();
        fx.set_kind(SubstitutionKind::Custom);
        fx.trigger([0.5, 0.9], 0.62, 17);
        fx.t = 0.6;
        assert!(fx.active);
        assert_eq!(fx.kind, SubstitutionKind::Custom);
        let input = ComposeInput {
            frame: &live,
            mask: Some(&mask),
            hands: &[],
            seal: None,
            clone_seal: None,
            plate: Some(&plate),
            fx: &fx,
        };

        // With a stored custom sprite, Custom draws it and never builds a procedural sprite.
        let mut comp_custom = Compositor::new();
        comp_custom.set_custom_sprite(Some(custom));
        let mut out_custom = RgbFrame::new(160, 120);
        comp_custom.compose(&input, &mut out_custom);
        assert_eq!(comp_custom.sprite.kind, SubstitutionKind::Log, "custom kind must not rebuild a procedural sprite");

        // Without a stored custom sprite, Custom falls back to the built-in log.
        let mut comp_fallback = Compositor::new();
        let mut out_fallback = RgbFrame::new(160, 120);
        comp_fallback.compose(&input, &mut out_fallback);
        assert_eq!(comp_fallback.sprite.kind, SubstitutionKind::Log);

        let diff = out_custom
            .data
            .iter()
            .zip(out_fallback.data.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff > 500, "custom render should differ from log fallback: {diff} differing bytes");

        // The upload's green pixels appear around the anchor.
        let ax = (fx.anchor[0] * 160.0) as i32;
        let ay = (fx.anchor[1] * 120.0) as i32;
        let mut green = 0;
        for y in (ay - 52).max(0)..(ay + 1).min(120) {
            for x in (ax - 36).max(0)..(ax + 36).min(160) {
                let p = out_custom.get(x as usize, y as usize);
                if p[1] > 170 && p[0] < 110 && p[2] < 120 && p[1] as i32 - p[0] as i32 > 90 {
                    green += 1;
                }
            }
        }
        assert!(green > 200, "custom green upload should be drawn around the anchor: {green} px");

        // Repeated frames are stable (no spurious rebuild / change).
        let mut out_again = RgbFrame::new(160, 120);
        comp_custom.compose(&input, &mut out_again);
        assert_eq!(out_custom.data, out_again.data);
        assert_eq!(comp_custom.sprite.kind, SubstitutionKind::Log);

        // Clearing the custom sprite falls back to the log.
        comp_custom.set_custom_sprite(None);
        let mut out_cleared = RgbFrame::new(160, 120);
        comp_custom.compose(&input, &mut out_cleared);
        assert_eq!(out_cleared.data, out_fallback.data, "cleared custom sprite uses the built-in log");
        assert_eq!(comp_custom.sprite.kind, SubstitutionKind::Log);

        // A custom sprite stored on the compositor is ignored for built-in kinds.
        let bytes = SubstitutionSprite::from_image_rgba(64, 64, &rgba).unwrap().to_rgba8();
        let custom2 = SubstitutionSprite::from_canvas_rgba(384, 384, &bytes).unwrap();
        let mut comp_builtin = Compositor::new();
        comp_builtin.set_custom_sprite(Some(custom2));
        let mut log_fx = KawarimiEffect::new();
        log_fx.trigger([0.5, 0.9], 0.62, 17);
        log_fx.t = 0.6;
        let log_in = ComposeInput {
            frame: &live,
            mask: Some(&mask),
            hands: &[],
            seal: None,
            clone_seal: None,
            plate: Some(&plate),
            fx: &log_fx,
        };
        let mut out_builtin = RgbFrame::new(160, 120);
        comp_builtin.compose(&log_in, &mut out_builtin);
        assert_eq!(out_builtin.data, out_fallback.data, "built-in kind must ignore the stored custom sprite");
        assert_eq!(comp_builtin.sprite.kind, SubstitutionKind::Log);
    }
}
