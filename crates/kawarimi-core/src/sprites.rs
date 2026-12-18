//! Procedurally drawn sprites. The substitution objects are painted in a cel-shaded anime
//! style (flat tones, hard shadow shapes, bold ink outline) at startup, so the app ships no
//! bitmap assets.

use crate::draw::{Canvas, mix_rgb};

/// Selectable substitution object shown by the effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubstitutionKind {
    Log,
    Barrel,
    Crate,
    Rock,
    TrainingDummy,
}

impl Default for SubstitutionKind {
    fn default() -> Self {
        Self::Log
    }
}

impl SubstitutionKind {
    /// All kinds in menu/index order (`index()` matches the position in this array).
    pub const ALL: [SubstitutionKind; 5] = [
        SubstitutionKind::Log,
        SubstitutionKind::Barrel,
        SubstitutionKind::Crate,
        SubstitutionKind::Rock,
        SubstitutionKind::TrainingDummy,
    ];

    pub fn index(self) -> u8 {
        match self {
            SubstitutionKind::Log => 0,
            SubstitutionKind::Barrel => 1,
            SubstitutionKind::Crate => 2,
            SubstitutionKind::Rock => 3,
            SubstitutionKind::TrainingDummy => 4,
        }
    }

    /// Inverse of `index()`; unknown values fall back to `Log`.
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => SubstitutionKind::Barrel,
            2 => SubstitutionKind::Crate,
            3 => SubstitutionKind::Rock,
            4 => SubstitutionKind::TrainingDummy,
            _ => SubstitutionKind::Log,
        }
    }

    /// Short English display name for menus.
    pub fn label(self) -> &'static str {
        match self {
            SubstitutionKind::Log => "Log",
            SubstitutionKind::Barrel => "Barrel",
            SubstitutionKind::Crate => "Crate",
            SubstitutionKind::Rock => "Rock",
            SubstitutionKind::TrainingDummy => "Training Dummy",
        }
    }

    /// One-line English description for menus / tooltips.
    pub fn description(self) -> &'static str {
        match self {
            SubstitutionKind::Log => "The classic substitution log with a fresh leaf sprout.",
            SubstitutionKind::Barrel => "A banded wooden barrel with iron hoops.",
            SubstitutionKind::Crate => "A sturdy wooden crate with planks and an X brace.",
            SubstitutionKind::Rock => "A mossy cel-shaded boulder.",
            SubstitutionKind::TrainingDummy => "A straw-stuffed training dummy with a painted bullseye.",
        }
    }
}

pub struct SubstitutionSprite {
    pub kind: SubstitutionKind,
    pub canvas: Canvas,
    pub width: u32,
    pub height: u32,
    /// Anchor point inside the sprite (bottom center, where the object meets the ground).
    pub anchor: [f32; 2],
}

/// Back-compat alias: the original log sprite is just the default substitution sprite.
pub type LogSprite = SubstitutionSprite;

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

// Cel palette: high-saturation wood, crisp light/dark bands, dark ink outline, bright leaves.
const OUTLINE: [f32; 3] = rgb(31, 17, 9);
const BARK_DEEP: [f32; 3] = rgb(86, 38, 15);
const BARK_SHADOW: [f32; 3] = rgb(137, 62, 21);
const BARK_MID: [f32; 3] = rgb(196, 97, 32);
const BARK_LIGHT: [f32; 3] = rgb(233, 146, 59);
const BARK_HI: [f32; 3] = rgb(248, 201, 110);
const BARK_GRAIN: [f32; 3] = rgb(112, 50, 18);
const KNOT_RING: [f32; 3] = rgb(122, 56, 20);
const KNOT_DEEP: [f32; 3] = rgb(56, 25, 10);
const FACE_BASE: [f32; 3] = rgb(246, 211, 152);
const FACE_LIGHT: [f32; 3] = rgb(253, 235, 190);
const FACE_SHADOW: [f32; 3] = rgb(214, 159, 94);
const FACE_RING: [f32; 3] = rgb(176, 118, 60);
const LEAF_DARK: [f32; 3] = rgb(34, 102, 44);
const LEAF_MID: [f32; 3] = rgb(76, 172, 66);
const LEAF_LIGHT: [f32; 3] = rgb(160, 224, 104);
const LEAF_VEIN: [f32; 3] = rgb(216, 242, 164);
const STEM: [f32; 3] = rgb(62, 140, 54);

const SIZE: usize = 384;
const CX: f32 = 192.0;
const Y_TOP: f32 = 96.0;
const Y_BOT: f32 = 358.0;

/// Half-width of the trunk at height `y` (chunky cel-style bark bands + barrel curve + roots).
fn trunk_half_width(y: f32) -> f32 {
    let t = ((y - Y_TOP) / (Y_BOT - Y_TOP)).clamp(0.0, 1.0);
    let barrel = 68.0 + 8.0 * (std::f32::consts::PI * t).sin();
    let band = (((y - Y_TOP) / 42.0).floor() as i32).clamp(0, 6) as usize;
    let chunk = [2.0f32, -4.5, 3.5, 4.0, -3.5, 2.5, -1.0][band];
    let mut hw = barrel + chunk;
    if y > 336.0 {
        let u = ((y - 336.0) / 22.0).clamp(0.0, 1.0);
        hw -= 14.0 * (1.0 - (1.0 - u * u).sqrt());
    }
    hw
}

fn curve(c: &mut Canvas, p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], width: f32, color: [f32; 3], a: f32) {
    let mut prev = p0;
    for i in 1..=16 {
        let t = i as f32 / 16.0;
        let mt = 1.0 - t;
        let x = mt * mt * p0[0] + 2.0 * mt * t * p1[0] + t * t * p2[0];
        let y = mt * mt * p0[1] + 2.0 * mt * t * p1[1] + t * t * p2[1];
        c.line(prev[0], prev[1], x, y, width, color, a);
        prev = [x, y];
    }
}

fn draw_leaf(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32) {
    let (s, co) = rot.sin_cos();
    let (px, py) = (-s, co); // perpendicular ("down" side of the leaf)
    let outline_w = 4.5;
    // Ink outline.
    c.ellipse(cx, cy, rx + outline_w, ry + outline_w, rot, OUTLINE, 1.0);
    // Base dark green, then cel bands toward the lit upper-left side.
    c.ellipse(cx, cy, rx, ry, rot, LEAF_DARK, 1.0);
    c.ellipse(cx - px * ry * 0.18 - co * rx * 0.05, cy - py * ry * 0.18 - s * rx * 0.05, rx * 0.90, ry * 0.76, rot, LEAF_MID, 1.0);
    c.ellipse(cx - px * ry * 0.36 - co * rx * 0.16, cy - py * ry * 0.36 - s * rx * 0.16, rx * 0.60, ry * 0.34, rot, LEAF_LIGHT, 0.95);
    // Central vein.
    let bx = cx - co * rx * 0.92;
    let by = cy - s * rx * 0.92;
    let tx = cx + co * rx * 0.80;
    let ty = cy + s * rx * 0.80;
    c.line(bx, by, tx, ty, 2.8, LEAF_VEIN, 0.92);
    // Two short side veins.
    for k in [-0.25f32, 0.25] {
        let qx = cx + co * rx * k;
        let qy = cy + s * rx * k;
        c.line(qx, qy, qx + px * ry * 0.52 + co * 8.0, qy + py * ry * 0.52 + s * 8.0, 1.8, LEAF_VEIN, 0.6);
        c.line(qx, qy, qx - px * ry * 0.52 - co * 2.0, qy - py * ry * 0.52 - s * 2.0, 1.8, LEAF_VEIN, 0.45);
    }
}

fn draw_blade(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32) {
    let (s, co) = rot.sin_cos();
    let (px, py) = (-s, co);
    c.ellipse(cx, cy, rx + 3.5, ry + 3.5, rot, OUTLINE, 1.0);
    c.ellipse(cx, cy, rx, ry, rot, LEAF_MID, 1.0);
    c.ellipse(cx - px * ry * 0.35, cy - py * ry * 0.35, rx * 0.5, ry * 0.5, rot, LEAF_LIGHT, 0.85);
    let _ = co;
    let _ = s;
}

/// Broken side branch with a cel-shaded cut face.
fn draw_stub(c: &mut Canvas, bx: f32, by: f32, angle: f32, len: f32, halfw: f32) {
    let (s, co) = angle.sin_cos();
    let (px, py) = (-s, co);
    let tip_x = bx + co * len;
    let tip_y = by + s * len;
    // Shaft ends inside the cut face so the face covers the round cap.
    let sx = tip_x - co * halfw * 0.55;
    let sy = tip_y - s * halfw * 0.55;
    // Outline capsule.
    c.line(bx, by, sx, sy, halfw * 2.0 + 13.0, OUTLINE, 1.0);
    // Base fill.
    c.line(bx, by, sx, sy, halfw * 2.0, BARK_MID, 1.0);
    // Cel highlight on the upper side and shadow on the lower side.
    c.line(bx - px * halfw * 0.46, by - py * halfw * 0.46, sx - px * halfw * 0.46, sy - py * halfw * 0.46, halfw * 0.95, BARK_LIGHT, 1.0);
    c.line(bx - px * halfw * 0.72, by - py * halfw * 0.72, sx - px * halfw * 0.72, sy - py * halfw * 0.72, halfw * 0.34, BARK_HI, 0.95);
    c.line(bx + px * halfw * 0.64, by + py * halfw * 0.64, sx + px * halfw * 0.64, sy + py * halfw * 0.64, halfw * 0.62, BARK_SHADOW, 1.0);
    // Two bark ring accents.
    for k in [0.34f32, 0.66] {
        let qx = bx + co * len * k;
        let qy = by + s * len * k;
        c.line(qx - px * halfw * 0.78, qy - py * halfw * 0.78, qx + px * halfw * 0.78, qy + py * halfw * 0.78, 3.4, BARK_GRAIN, 0.6);
    }
    // Cut face at the tip.
    c.ellipse(tip_x + co * 3.0, tip_y + s * 3.0, halfw * 0.66 + 5.5, halfw * 1.0 + 5.5, angle, OUTLINE, 1.0);
    c.ellipse(tip_x + co * 3.0, tip_y + s * 3.0, halfw * 0.66, halfw * 1.0, angle, FACE_BASE, 1.0);
    c.ellipse(tip_x + co * 5.0 + px * 1.5, tip_y + s * 5.0 + py * 1.5, halfw * 0.40, halfw * 0.74, angle, FACE_SHADOW, 1.0);
    c.ellipse(tip_x + co * 2.6, tip_y + s * 2.6, halfw * 0.46, halfw * 0.74, angle, FACE_BASE, 1.0);
    c.ellipse_ring(tip_x + co * 3.0, tip_y + s * 3.0, halfw * 0.30, halfw * 0.52, angle, 3.0, FACE_RING, 0.95);
}

impl SubstitutionSprite {
    /// Builds the default log sprite (same as `build_kind(SubstitutionKind::Log)`).
    pub fn build() -> Self {
        Self::build_kind(SubstitutionKind::Log)
    }

    pub fn build_kind(kind: SubstitutionKind) -> Self {
        match kind {
            SubstitutionKind::Log => build_log(),
            SubstitutionKind::Barrel => build_barrel(),
            SubstitutionKind::Crate => build_crate(),
            SubstitutionKind::Rock => build_rock(),
            SubstitutionKind::TrainingDummy => build_training_dummy(),
        }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        self.canvas.to_rgba8()
    }
}

fn build_log() -> SubstitutionSprite {
        let mut c = Canvas::new(SIZE, SIZE);

        // --- Sprout stem and leaves (behind the trunk, top right) ---------------------------
        curve(&mut c, [236.0, 98.0], [248.0, 66.0], [284.0, 46.0], 11.0, OUTLINE, 1.0);
        curve(&mut c, [236.0, 98.0], [248.0, 66.0], [284.0, 46.0], 5.5, STEM, 1.0);
        // Small twig for the third leaf.
        curve(&mut c, [283.0, 46.0], [300.0, 48.0], [314.0, 58.0], 8.5, OUTLINE, 1.0);
        curve(&mut c, [283.0, 46.0], [300.0, 48.0], [314.0, 58.0], 3.6, STEM, 1.0);
        draw_leaf(&mut c, 262.0, 27.0, 24.0, 10.5, -1.08);
        draw_leaf(&mut c, 306.0, 38.0, 31.0, 13.5, -0.44);
        draw_leaf(&mut c, 332.0, 64.0, 19.0, 8.5, 0.22);

        // --- Side stubs (behind the trunk) --------------------------------------------------
        draw_stub(&mut c, 250.0, 160.0, -0.10, 78.0, 19.0);
        draw_stub(&mut c, 132.0, 262.0, 3.32, 66.0, 16.5);

        // --- Main trunk: ink outline + flat cel-shaded wood ---------------------------------
        for y in 90..SIZE {
            let yf = y as f32 + 0.5;
            for x in 54..330 {
                let xf = x as f32 + 0.5;
                let hw = trunk_half_width(yf);
                let dx = xf - CX;
                if dx.abs() > hw + 10.0 {
                    continue;
                }
                let mut sdf = dx.abs() - hw;
                if yf < Y_TOP {
                    sdf = sdf.max(Y_TOP - yf);
                }
                if yf > Y_BOT {
                    sdf = sdf.max(yf - Y_BOT);
                }
                let cov_out = (0.5 - (sdf - 6.5)).clamp(0.0, 1.0);
                if cov_out <= 0.0 {
                    continue;
                }
                c.blend(x, y, OUTLINE, cov_out);
                let cov_fill = (0.5 - sdf).clamp(0.0, 1.0);
                if cov_fill <= 0.0 {
                    continue;
                }
                // Flat cel bands across the width (lit from the left).
                let s = (dx / hw.max(1.0)).clamp(-1.3, 1.3);
                let aa = |b: f32| -> f32 { ((s - b) / 0.024 + 0.5).clamp(0.0, 1.0) };
                let sh_b = 0.34 + 0.05 * (yf * 0.052 + 0.4).sin();
                let deep_b = 0.74 + 0.035 * (yf * 0.045 + 1.1).sin();
                let li_b = -0.36 + 0.05 * (yf * 0.047 + 1.7).sin();
                let hi_b = -0.72 + 0.03 * (yf * 0.06 + 0.3).sin();
                let mut col = BARK_MID;
                col = mix_rgb(col, BARK_LIGHT, 1.0 - aa(li_b));
                col = mix_rgb(col, BARK_HI, (1.0 - aa(hi_b)) * 0.95);
                col = mix_rgb(col, BARK_SHADOW, aa(sh_b));
                col = mix_rgb(col, BARK_DEEP, aa(deep_b));

                // Crisp cast shadow under the cut-face rim.
                if dx.abs() < 78.0 {
                    let edge = 99.0 + 27.0 * (1.0 - (dx / 78.0).powi(2)).max(0.0).sqrt();
                    let shadow_h = 10.0 + 3.0 * (dx * 0.08).sin();
                    let k = 1.0 - ((yf - (edge + shadow_h)) / 1.8 + 0.5).clamp(0.0, 1.0);
                    if k > 0.0 && yf > edge - 6.0 {
                        col = mix_rgb(col, BARK_SHADOW, k * 0.9);
                    }
                }
                // Base shadow band.
                let base_edge = 337.0 + 5.0 * (dx * 0.06).sin();
                if yf > base_edge - 1.0 {
                    let k = ((yf - base_edge) / 1.8 + 0.5).clamp(0.0, 1.0);
                    col = mix_rgb(col, BARK_DEEP, k * 0.88);
                }
                c.blend(x, y, col, cov_fill);
            }
        }

        // --- Stylised wood grain strokes ----------------------------------------------------
        curve(&mut c, [166.0, 138.0], [150.0, 168.0], [148.0, 194.0], 4.2, BARK_GRAIN, 0.85);
        curve(&mut c, [150.0, 240.0], [146.0, 264.0], [158.0, 288.0], 4.0, BARK_GRAIN, 0.85);
        curve(&mut c, [240.0, 140.0], [250.0, 162.0], [252.0, 184.0], 4.0, BARK_GRAIN, 0.8);
        curve(&mut c, [204.0, 300.0], [196.0, 320.0], [206.0, 338.0], 4.2, BARK_GRAIN, 0.85);
        c.line(136.0, 178.0, 141.0, 192.0, 3.6, BARK_GRAIN, 0.8);
        c.line(244.0, 226.0, 248.0, 242.0, 3.4, BARK_GRAIN, 0.75);
        c.line(180.0, 292.0, 187.0, 312.0, 3.4, BARK_GRAIN, 0.75);
        c.line(212.0, 248.0, 218.0, 260.0, 3.2, BARK_GRAIN, 0.7);

        // --- Knots with bold cel rings ------------------------------------------------------
        let knot = |c: &mut Canvas, kx: f32, ky: f32, rx: f32, ry: f32, rot: f32| {
            c.ellipse(kx, ky, rx + 5.0, ry + 5.0, rot, OUTLINE, 1.0);
            c.ellipse(kx, ky, rx, ry, rot, KNOT_RING, 1.0);
            c.ellipse(kx, ky, rx * 0.68, ry * 0.68, rot, BARK_MID, 1.0);
            c.ellipse_ring(kx, ky, rx * 0.40, ry * 0.40, rot, 3.4, OUTLINE, 0.9);
            c.ellipse(kx, ky, rx * 0.24, ry * 0.24, rot, KNOT_DEEP, 1.0);
            c.ellipse(kx - rx * 0.42, ky - ry * 0.40, rx * 0.16, ry * 0.22, rot, BARK_HI, 0.85);
        };
        knot(&mut c, 158.0, 196.0, 15.0, 20.0, -0.10);
        knot(&mut c, 238.0, 286.0, 12.5, 16.5, 0.15);

        // Carved leaf-village-style swirl emblem (anime nod) on the upper trunk.
        let emblem = [0.23, 0.11, 0.05];
        c.arc(194.0, 164.0, 15.0, 4.8, 0.55, 4.95, emblem, 0.82);
        c.arc(194.0, 164.0, 7.6, 4.2, 5.25, 4.95 + std::f32::consts::TAU, emblem, 0.82);
        c.line(206.0, 170.5, 219.0, 179.0, 4.2, emblem, 0.8);
        c.ellipse(212.0, 151.0, 8.0, 4.0, -0.55, emblem, 0.82);

        // --- Top cut face -------------------------------------------------------------------
        let (face_cx, face_cy) = (192.0f32, 97.0f32);
        let (frx, fry, frot) = (78.0f32, 27.0f32, -0.05f32);
        let (fs, fc) = frot.sin_cos();
        for y in 58..138 {
            let yf = y as f32 + 0.5;
            for x in 100..284 {
                let xf = x as f32 + 0.5;
                let dx = xf - face_cx;
                let dy = yf - face_cy;
                let u = dx * fc + dy * fs;
                let v = -dx * fs + dy * fc;
                let q = ((u / frx) * (u / frx) + (v / fry) * (v / fry)).sqrt();
                if q > 1.45 {
                    continue;
                }
                let sdf = (q - 1.0) * fry;
                let cov_out = (0.5 - (sdf - 5.5)).clamp(0.0, 1.0);
                if cov_out <= 0.0 {
                    continue;
                }
                c.blend(x, y, OUTLINE, cov_out);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let mut col = FACE_BASE;
                // Hard shadow crescent on the lower-right.
                let sh = (u / frx) * 0.60 + (v / fry) * 0.62;
                let k_sh = ((sh - 0.30) / 0.07 + 0.5).clamp(0.0, 1.0);
                col = mix_rgb(col, FACE_SHADOW, k_sh);
                // Hard highlight crescent on the upper-left.
                let hl = -(u / frx) * 0.62 - (v / fry) * 0.55;
                let k_hl = ((hl - 0.52) / 0.12 + 0.5).clamp(0.0, 1.0);
                col = mix_rgb(col, FACE_LIGHT, k_hl * 0.9);
                // Growth rings (crisp cel bands).
                for (rr, wdt, alpha) in [(0.72f32, 0.055f32, 0.92f32), (0.50, 0.05, 0.85), (0.27, 0.045, 0.8)] {
                    let band = 1.0 - (((q - rr).abs() - wdt * 0.5) / 0.008 + 0.5).clamp(0.0, 1.0);
                    col = mix_rgb(col, FACE_RING, band * alpha);
                }
                if q < 0.085 {
                    col = mix_rgb(col, FACE_RING, 0.9);
                }
                c.blend(x, y, col, cov);
            }
        }
        // Cracks radiating from the center of the cut face.
        c.line(194.0, 99.0, 226.0, 108.0, 3.0, FACE_RING, 0.95);
        c.line(226.0, 108.0, 233.0, 104.0, 2.2, FACE_RING, 0.85);
        c.line(190.0, 96.0, 162.0, 87.0, 2.4, FACE_RING, 0.85);
        c.line(220.0, 88.0, 236.0, 84.0, 2.0, FACE_RING, 0.7);

        // --- Grass tufts and fallen leaves at the base --------------------------------------
        draw_blade(&mut c, 86.0, 356.0, 6.0, 17.0, -0.85);
        draw_blade(&mut c, 98.0, 352.0, 6.5, 19.0, -0.42);
        draw_blade(&mut c, 110.0, 358.0, 5.5, 14.0, -0.12);
        draw_blade(&mut c, 278.0, 358.0, 5.5, 15.0, 0.18);
        draw_blade(&mut c, 289.0, 352.0, 6.5, 18.0, 0.48);
        draw_blade(&mut c, 300.0, 358.0, 6.0, 15.0, 0.82);
        draw_leaf(&mut c, 70.0, 365.0, 16.0, 6.8, 0.22);
        draw_leaf(&mut c, 305.0, 366.0, 15.0, 6.2, -0.28);

        SubstitutionSprite { kind: SubstitutionKind::Log, canvas: c, width: SIZE as u32, height: SIZE as u32, anchor: [192.0, 362.0] }
}

// ---------------------------------------------------------------------------------------------
// Shared helpers for the extra substitution objects
// ---------------------------------------------------------------------------------------------

const SPRITE_ANCHOR: [f32; 2] = [192.0, 362.0];

fn sprite_from_canvas(kind: SubstitutionKind, c: Canvas) -> SubstitutionSprite {
    SubstitutionSprite { kind, canvas: c, width: SIZE as u32, height: SIZE as u32, anchor: SPRITE_ANCHOR }
}

/// Signed distance to a simple polygon (negative inside), plus 1 px-ish AA coverage helpers.
fn polygon_signed_distance(pts: &[[f32; 2]], x: f32, y: f32) -> f32 {
    let n = pts.len();
    let mut inside = false;
    let mut min_d2 = f32::MAX;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if (a[1] > y) != (b[1] > y) {
            let t = (y - a[1]) / (b[1] - a[1]);
            if x < a[0] + t * (b[0] - a[0]) {
                inside = !inside;
            }
        }
        let vx = b[0] - a[0];
        let vy = b[1] - a[1];
        let l2 = (vx * vx + vy * vy).max(1e-6);
        let t = (((x - a[0]) * vx + (y - a[1]) * vy) / l2).clamp(0.0, 1.0);
        let qx = a[0] + vx * t;
        let qy = a[1] + vy * t;
        let d2 = (x - qx) * (x - qx) + (y - qy) * (y - qy);
        if d2 < min_d2 {
            min_d2 = d2;
        }
    }
    let d = min_d2.sqrt();
    if inside { -d } else { d }
}

/// Filled polygon with a bold ink outline and a per-pixel paint callback `(x, y, sdf) -> rgb`.
fn fill_polygon(
    c: &mut Canvas,
    pts: &[[f32; 2]],
    outline_w: f32,
    paint: impl Fn(f32, f32, f32) -> [f32; 3],
) {
    let (mut minx, mut maxx, mut miny, mut maxy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in pts {
        minx = minx.min(p[0]);
        maxx = maxx.max(p[0]);
        miny = miny.min(p[1]);
        maxy = maxy.max(p[1]);
    }
    let pad = outline_w + 2.0;
    let x0 = (minx - pad).floor().max(0.0) as usize;
    let x1 = (maxx + pad).ceil().min(c.w as f32 - 1.0).max(0.0) as usize;
    let y0 = (miny - pad).floor().max(0.0) as usize;
    let y1 = (maxy + pad).ceil().min(c.h as f32 - 1.0).max(0.0) as usize;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let xf = x as f32 + 0.5;
            let yf = y as f32 + 0.5;
            let sdf = polygon_signed_distance(pts, xf, yf);
            if outline_w > 0.0 {
                let cov_out = (0.5 - (sdf - outline_w)).clamp(0.0, 1.0);
                if cov_out > 0.0 {
                    c.blend(x, y, OUTLINE, cov_out);
                }
            }
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov > 0.0 {
                c.blend(x, y, paint(xf, yf, sdf), cov);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Barrel: staved oak with steel hoops and a plank lid
// ---------------------------------------------------------------------------------------------

const BARREL_TOP: f32 = 112.0;
const BARREL_BOT: f32 = 356.0;
const BARREL_HOOPS: [(f32, f32); 2] = [(140.0, 166.0), (290.0, 316.0)];

const BARREL_DEEP: [f32; 3] = rgb(78, 34, 14);
const BARREL_SHADOW: [f32; 3] = rgb(122, 56, 22);
const BARREL_MID: [f32; 3] = rgb(188, 98, 38);
const BARREL_LIGHT: [f32; 3] = rgb(230, 142, 60);
const BARREL_HI: [f32; 3] = rgb(248, 201, 116);
const BARREL_GRAIN: [f32; 3] = rgb(102, 44, 16);
const HOOP_DEEP: [f32; 3] = rgb(48, 55, 70);
const HOOP_SHADOW: [f32; 3] = rgb(82, 92, 110);
const HOOP_MID: [f32; 3] = rgb(118, 132, 152);
const HOOP_LIGHT: [f32; 3] = rgb(176, 190, 208);
const HOOP_HI: [f32; 3] = rgb(232, 240, 250);

fn barrel_half_width(y: f32) -> f32 {
    let t = ((y - BARREL_TOP) / (BARREL_BOT - BARREL_TOP)).clamp(0.0, 1.0);
    86.0 + 30.0 * (std::f32::consts::PI * t).sin().powf(0.72)
}

fn build_barrel() -> SubstitutionSprite {
    let mut c = Canvas::new(SIZE, SIZE);

    // --- Staved body: ink outline, cel-shaded oak, vertical stave seams and steel hoops -----
    for y in 102..364 {
        let yf = y as f32 + 0.5;
        for x in 54..330 {
            let xf = x as f32 + 0.5;
            let hw = barrel_half_width(yf);
            let dx = xf - CX;
            if dx.abs() > hw + 10.0 {
                continue;
            }
            let mut sdf = dx.abs() - hw;
            if yf < BARREL_TOP {
                sdf = sdf.max(BARREL_TOP - yf);
            }
            if yf > BARREL_BOT {
                sdf = sdf.max(yf - BARREL_BOT);
            }
            let cov_out = (0.5 - (sdf - 6.5)).clamp(0.0, 1.0);
            if cov_out <= 0.0 {
                continue;
            }
            c.blend(x, y, OUTLINE, cov_out);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (dx / hw.max(1.0)).clamp(-1.3, 1.3);
            let aa = |b: f32| -> f32 { ((s - b) / 0.026 + 0.5).clamp(0.0, 1.0) };
            let mut col = BARREL_MID;
            col = mix_rgb(col, BARREL_LIGHT, 1.0 - aa(-0.34));
            col = mix_rgb(col, BARREL_HI, (1.0 - aa(-0.72)) * 0.9);
            col = mix_rgb(col, BARREL_SHADOW, aa(0.30));
            col = mix_rgb(col, BARREL_DEEP, aa(0.76));

            // Subtle alternating stave tone and crisp stave seams that follow the bulge.
            let stave = (((s + 1.0) * 0.5 * 5.0).floor() as i32).clamp(0, 4);
            if stave % 2 == 1 {
                col = mix_rgb(col, BARREL_SHADOW, 0.08);
            }
            for seam in [-0.70f32, -0.32, 0.32, 0.70] {
                let k = (1.0 - ((dx - seam * hw).abs() - 1.0) / 1.5).clamp(0.0, 1.0);
                if k > 0.0 {
                    col = mix_rgb(col, BARREL_GRAIN, k * 0.8);
                }
            }

            // Hard cast shadow under the top lid rim.
            if dx.abs() < 86.0 {
                let edge = 112.0 + 25.0 * (1.0 - (dx / 86.0).powi(2)).max(0.0).sqrt();
                if yf > edge - 0.5 && yf < edge + 9.5 {
                    let k = ((yf - edge + 0.5) / 1.5).clamp(0.0, 1.0)
                        * (1.0 - ((yf - (edge + 8.0)) / 1.5 + 0.5).clamp(0.0, 1.0));
                    col = mix_rgb(col, BARREL_DEEP, k * 0.7);
                }
            }
            // Base shadow band.
            let base_edge = 336.0 + 4.0 * (dx * 0.06).sin();
            if yf > base_edge - 1.0 {
                let k = ((yf - base_edge) / 1.8 + 0.5).clamp(0.0, 1.0);
                col = mix_rgb(col, BARREL_DEEP, k * 0.85);
            }

            // Steel hoops wrapped around the staves.
            let mut in_hoop = 0.0f32;
            let mut hoop_edge = 1.0f32;
            for (hy0, hy1) in BARREL_HOOPS {
                if yf >= hy0 - 0.5 && yf <= hy1 + 0.5 {
                    let k = ((yf - hy0) + 0.5).clamp(0.0, 1.0) * ((hy1 - yf) + 0.5).clamp(0.0, 1.0);
                    if k > in_hoop {
                        in_hoop = k;
                        hoop_edge = ((yf - hy0).min(hy1 - yf) / 2.6).clamp(0.0, 1.0);
                    }
                }
            }
            if in_hoop > 0.0 {
                let mut hcol = HOOP_MID;
                hcol = mix_rgb(hcol, HOOP_LIGHT, 1.0 - aa(-0.28));
                hcol = mix_rgb(hcol, HOOP_HI, (1.0 - aa(-0.68)) * 0.95);
                hcol = mix_rgb(hcol, HOOP_SHADOW, aa(0.26));
                hcol = mix_rgb(hcol, HOOP_DEEP, aa(0.72));
                if hoop_edge < 1.0 {
                    hcol = mix_rgb(hcol, OUTLINE, (1.0 - hoop_edge) * 0.95);
                }
                col = mix_rgb(col, hcol, in_hoop);
            }
            c.blend(x, y, col, cov);
        }
    }

    // Short curved grain strokes on the staves between the hoops.
    curve(&mut c, [154.0, 186.0], [146.0, 210.0], [150.0, 236.0], 4.0, BARREL_GRAIN, 0.7);
    curve(&mut c, [236.0, 196.0], [242.0, 214.0], [240.0, 232.0], 4.0, BARREL_GRAIN, 0.7);
    curve(&mut c, [172.0, 322.0], [180.0, 334.0], [174.0, 348.0], 3.6, BARREL_GRAIN, 0.65);
    curve(&mut c, [224.0, 326.0], [218.0, 338.0], [226.0, 348.0], 3.6, BARREL_GRAIN, 0.65);

    // Rivets on the hoops.
    for (hy0, hy1) in BARREL_HOOPS {
        let cy = (hy0 + hy1) * 0.5;
        let hw = barrel_half_width(cy);
        for side in [-1.0f32, 1.0] {
            let rx = CX + side * hw * 0.72;
            c.circle(rx, cy, 6.2, OUTLINE, 1.0);
            c.circle(rx, cy, 4.0, HOOP_LIGHT, 1.0);
            c.circle(rx - 1.2, cy - 1.2, 1.7, HOOP_HI, 0.95);
        }
    }

    // --- Top lid: elliptical wooden head with raised rim and planks -------------------------
    let (lid_cx, lid_cy, lid_rx, lid_ry, lid_rot) = (192.0f32, 112.0f32, 86.0f32, 25.0f32, -0.03f32);
    let (ls, lc) = lid_rot.sin_cos();
    for y in 70..146 {
        let yf = y as f32 + 0.5;
        for x in 96..288 {
            let xf = x as f32 + 0.5;
            let dx = xf - lid_cx;
            let dy = yf - lid_cy;
            let u = dx * lc + dy * ls;
            let v = -dx * ls + dy * lc;
            let q = ((u / lid_rx) * (u / lid_rx) + (v / lid_ry) * (v / lid_ry)).sqrt();
            if q > 1.5 {
                continue;
            }
            let sdf = (q - 1.0) * lid_ry;
            let cov_out = (0.5 - (sdf - 6.0)).clamp(0.0, 1.0);
            if cov_out <= 0.0 {
                continue;
            }
            c.blend(x, y, OUTLINE, cov_out);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (u / lid_rx).clamp(-1.3, 1.3);
            let aa = |b: f32| -> f32 { ((s - b) / 0.05 + 0.5).clamp(0.0, 1.0) };
            let qi = ((u / 66.0) * (u / 66.0) + (v / 16.5) * (v / 16.5)).sqrt();
            let col = if qi <= 1.0 {
                // Inner recessed lid planks.
                let mut wood = BARREL_LIGHT;
                wood = mix_rgb(wood, BARREL_HI, (1.0 - aa(-0.35)) * 0.55);
                wood = mix_rgb(wood, BARREL_SHADOW, aa(0.38) * 0.7);
                let sh = (u / 66.0) * 0.55 + (v / 16.5) * 0.62;
                wood = mix_rgb(wood, BARREL_SHADOW, ((sh - 0.28) / 0.1 + 0.5).clamp(0.0, 1.0) * 0.6);
                for k in [-8.0f32, 1.0, 10.0] {
                    let band = 1.0 - ((v - k).abs() / 1.2).clamp(0.0, 1.0);
                    if band > 0.0 {
                        wood = mix_rgb(wood, BARREL_GRAIN, band * 0.7);
                    }
                }
                // Dark inner lip where the lid meets the rim.
                let lip = ((qi - 0.9) / 0.1).clamp(0.0, 1.0);
                mix_rgb(wood, BARREL_DEEP, lip * 0.55)
            } else {
                // Raised rim.
                let mut rim = BARREL_MID;
                rim = mix_rgb(rim, BARREL_LIGHT, 1.0 - aa(-0.25));
                rim = mix_rgb(rim, BARREL_HI, (1.0 - aa(-0.68)) * 0.85);
                rim = mix_rgb(rim, BARREL_SHADOW, aa(0.3));
                mix_rgb(rim, BARREL_DEEP, aa(0.76))
            };
            c.blend(x, y, col, cov);
        }
    }

    sprite_from_canvas(SubstitutionKind::Barrel, c)
}

// ---------------------------------------------------------------------------------------------
// Crate: 3/4-view wooden box with planks, framed panel, X brace and iron nails
// ---------------------------------------------------------------------------------------------

const CRATE_DEEP: [f32; 3] = rgb(84, 40, 16);
const CRATE_SHADOW: [f32; 3] = rgb(132, 68, 28);
const CRATE_SIDE: [f32; 3] = rgb(112, 58, 26);
const CRATE_SIDE_LIGHT: [f32; 3] = rgb(148, 82, 38);
const CRATE_PANEL: [f32; 3] = rgb(172, 94, 38);
const CRATE_MID: [f32; 3] = rgb(198, 116, 46);
const CRATE_BOARD: [f32; 3] = rgb(222, 146, 64);
const CRATE_LIGHT: [f32; 3] = rgb(232, 158, 72);
const CRATE_HI: [f32; 3] = rgb(250, 211, 130);
const CRATE_GRAIN: [f32; 3] = rgb(102, 46, 16);
const NAIL_LIGHT: [f32; 3] = rgb(198, 206, 218);
const NAIL_MID: [f32; 3] = rgb(118, 126, 140);

fn build_crate() -> SubstitutionSprite {
    let mut c = Canvas::new(SIZE, SIZE);

    // --- Top face: receding planks lit from above -------------------------------------------
    let top = [[88.0f32, 146.0], [122.0, 112.0], [310.0, 112.0], [276.0, 146.0]];
    fill_polygon(&mut c, &top, 6.0, |x, y, _| {
        let t = ((146.0 - y) / 34.0).clamp(0.0, 1.0);
        let xf = x - 34.0 * t;
        let sx = ((xf - 88.0) / 188.0).clamp(0.0, 1.0);
        let mut col = CRATE_LIGHT;
        if sx > 0.58 {
            col = mix_rgb(col, CRATE_MID, ((sx - 0.56) / 0.1).clamp(0.0, 1.0) * 0.6);
        }
        if sx < 0.24 {
            col = mix_rgb(col, CRATE_HI, ((0.26 - sx) / 0.1).clamp(0.0, 1.0) * 0.75);
        }
        for k in [1, 2, 3] {
            let bound = 88.0 + 188.0 * k as f32 / 4.0;
            let seam = 1.0 - ((xf - bound).abs() / 1.4).clamp(0.0, 1.0);
            if seam > 0.0 {
                col = mix_rgb(col, CRATE_GRAIN, seam * 0.6);
            }
        }
        col
    });

    // --- Right side face: darker shaded boards ----------------------------------------------
    let side = [[276.0f32, 146.0], [310.0, 112.0], [310.0, 320.0], [276.0, 354.0]];
    fill_polygon(&mut c, &side, 6.0, |x, y, _| {
        let t = ((y - 112.0) / 242.0).clamp(0.0, 1.0);
        let mut col = CRATE_SIDE;
        if t < 0.22 {
            col = mix_rgb(col, CRATE_SIDE_LIGHT, (0.22 - t) / 0.22 * 0.85);
        }
        if t > 0.7 {
            col = mix_rgb(col, CRATE_DEEP, ((t - 0.68) / 0.16).clamp(0.0, 1.0) * 0.75);
        }
        let u = (x - 276.0) / 34.0;
        for k in [0.36f32, 0.7] {
            let seam = 1.0 - ((u - k).abs() * 34.0 / 1.2).clamp(0.0, 1.0);
            if seam > 0.0 {
                col = mix_rgb(col, CRATE_DEEP, seam * 0.55);
            }
        }
        col
    });

    // --- Front face: framed planks with bevel and contact shadow ----------------------------
    let front = [[88.0f32, 146.0], [276.0, 146.0], [276.0, 354.0], [88.0, 354.0]];
    fill_polygon(&mut c, &front, 6.0, |x, y, _| {
        let inner = x > 112.0 && x < 252.0 && y > 170.0 && y < 330.0;
        let mut col = if inner { CRATE_PANEL } else { CRATE_MID };
        if inner {
            let sx = (x - 112.0) / 140.0;
            if sx < 0.26 {
                col = mix_rgb(col, CRATE_MID, ((0.28 - sx) / 0.12).clamp(0.0, 1.0) * 0.85);
            }
            if sx > 0.66 {
                col = mix_rgb(col, CRATE_SHADOW, ((sx - 0.64) / 0.12).clamp(0.0, 1.0) * 0.85);
            }
        } else {
            let sx = (x - 88.0) / 188.0;
            let sy = (y - 146.0) / 208.0;
            if sx + sy < 0.34 {
                col = mix_rgb(col, CRATE_LIGHT, ((0.34 - (sx + sy)) / 0.12).clamp(0.0, 1.0) * 0.9);
            }
            if sx + sy > 1.36 {
                col = mix_rgb(col, CRATE_SHADOW, (((sx + sy) - 1.34) / 0.12).clamp(0.0, 1.0) * 0.85);
            }
        }
        // Recessed bevel line around the inner panel.
        let inset_d = (x - 112.0).min(252.0 - x).min(y - 170.0).min(330.0 - y);
        if x > 106.0 && x < 258.0 && y > 164.0 && y < 336.0 && inset_d.abs() < 2.4 {
            let bevel = 1.0 - (inset_d.abs() / 2.4).clamp(0.0, 1.0);
            col = mix_rgb(col, CRATE_GRAIN, bevel * 0.85);
        }
        // Horizontal plank seams across the whole face.
        for k in [1, 2, 3] {
            let sy = 146.0 + 208.0 * k as f32 / 4.0;
            let seam = 1.0 - ((y - sy).abs() / 1.5).clamp(0.0, 1.0);
            if seam > 0.0 {
                col = mix_rgb(col, CRATE_GRAIN, seam * 0.65);
            }
        }
        // Inner panel drop shadow under the top rail and left stile.
        if inner {
            let top_sh = ((y - 170.0) / 9.0).clamp(0.0, 1.0);
            if top_sh < 1.0 {
                col = mix_rgb(col, CRATE_DEEP, (1.0 - top_sh) * 0.55);
            }
            let left_sh = ((x - 112.0) / 7.0).clamp(0.0, 1.0);
            if left_sh < 1.0 {
                col = mix_rgb(col, CRATE_DEEP, (1.0 - left_sh) * 0.4);
            }
        }
        // Base contact shadow.
        if y > 338.0 {
            col = mix_rgb(col, CRATE_DEEP, ((y - 338.0) / 10.0).clamp(0.0, 1.0) * 0.6);
        }
        col
    });

    // --- X brace: two overlapping boards with ink outlines, highlights and shadows ----------
    let boards = [
        ([110.0f32, 168.0], [254.0f32, 332.0]),
        ([254.0f32, 168.0], [110.0f32, 332.0]),
    ];
    for (a, b) in boards {
        c.line(a[0], a[1], b[0], b[1], 29.0, OUTLINE, 1.0);
        c.line(a[0], a[1], b[0], b[1], 20.0, CRATE_BOARD, 1.0);
        // Shadow and highlight strips on opposite board edges.
        c.line(a[0] + 3.2, a[1] + 3.2, b[0] + 3.2, b[1] + 3.2, 6.5, CRATE_SHADOW, 0.7);
        c.line(a[0] - 2.4, a[1] - 2.4, b[0] - 2.4, b[1] - 2.4, 6.0, CRATE_HI, 0.82);
    }

    // Iron nails at the four brace ends.
    for (nx, ny) in [(110.0f32, 168.0f32), (254.0, 168.0), (110.0, 332.0), (254.0, 332.0)] {
        c.circle(nx, ny, 6.0, OUTLINE, 1.0);
        c.circle(nx, ny, 4.0, NAIL_MID, 1.0);
        c.circle(nx - 1.1, ny - 1.1, 1.6, NAIL_LIGHT, 0.95);
    }

    sprite_from_canvas(SubstitutionKind::Crate, c)
}

// ---------------------------------------------------------------------------------------------
// Rock: faceted cel-shaded boulder with moss patches and rubble
// ---------------------------------------------------------------------------------------------

const ROCK_HI: [f32; 3] = rgb(206, 214, 224);
const ROCK_LIGHT: [f32; 3] = rgb(176, 184, 196);
const ROCK_MID: [f32; 3] = rgb(140, 148, 162);
const ROCK_SHADOW: [f32; 3] = rgb(100, 108, 124);
const ROCK_DEEP: [f32; 3] = rgb(66, 72, 88);
const ROCK_CRACK: [f32; 3] = rgb(40, 44, 58);

fn build_rock() -> SubstitutionSprite {
    let mut c = Canvas::new(SIZE, SIZE);

    // --- Boulder silhouette with crisp lit / shadow planes ----------------------------------
    let rock_pts = [
        [92.0f32, 340.0],
        [70.0, 282.0],
        [84.0, 214.0],
        [126.0, 148.0],
        [182.0, 112.0],
        [240.0, 120.0],
        [286.0, 160.0],
        [310.0, 224.0],
        [308.0, 286.0],
        [282.0, 338.0],
        [238.0, 358.0],
        [142.0, 358.0],
    ];
    fill_polygon(&mut c, &rock_pts, 5.5, |x, y, _| {
        let diag = y - (300.0 - 0.52 * (x - 70.0));
        let mut col;
        if diag < -70.0 {
            col = ROCK_LIGHT;
            if diag < -112.0 {
                col = mix_rgb(col, ROCK_HI, ((-112.0 - diag) / 16.0).clamp(0.0, 1.0) * 0.9);
            }
        } else if diag < 0.0 {
            col = ROCK_MID;
            if x < 150.0 && y < 240.0 {
                col = mix_rgb(col, ROCK_LIGHT, ((150.0 - x) / 55.0).clamp(0.0, 1.0) * 0.35);
            }
        } else {
            col = ROCK_SHADOW;
            if diag > 86.0 {
                col = mix_rgb(col, ROCK_DEEP, ((diag - 86.0) / 18.0).clamp(0.0, 1.0) * 0.9);
            }
        }
        // Chipped facet on the right flank of the lit plane.
        let chip = (x - 248.0) / 44.0 + (y - 214.0) / 58.0;
        if chip > 0.12 && x > 236.0 && y < 300.0 && diag < 0.0 {
            col = mix_rgb(col, ROCK_SHADOW, ((chip - 0.12) / 0.08).clamp(0.0, 1.0) * 0.75);
        }
        col
    });

    // Moss patches on the sunlit shoulder (kept inside the silhouette).
    for (mx, my, mrx, mry, rot) in
        [(142.0f32, 174.0f32, 21.0f32, 7.0f32, -0.5f32), (164.0, 151.0, 13.0, 4.5, -0.32)]
    {
        c.ellipse(mx, my, mrx + 2.2, mry + 2.2, rot, LEAF_DARK, 1.0);
        c.ellipse(mx, my, mrx, mry, rot, LEAF_MID, 1.0);
        c.ellipse(mx - mrx * 0.15, my - mry * 0.2, mrx * 0.55, mry * 0.45, rot, LEAF_LIGHT, 0.95);
    }

    // Crisp facet ridges and cracks.
    let ridge = |c: &mut Canvas, pts: &[[f32; 2]], w: f32, a: f32| {
        for seg in pts.windows(2) {
            c.line(seg[0][0], seg[0][1], seg[1][0], seg[1][1], w, ROCK_CRACK, a);
        }
    };
    ridge(&mut c, &[[118.0, 214.0], [154.0, 232.0], [176.0, 274.0]], 3.6, 0.55);
    ridge(&mut c, &[[176.0, 274.0], [204.0, 268.0], [236.0, 292.0]], 3.2, 0.45);
    ridge(&mut c, &[[166.0, 168.0], [182.0, 196.0], [172.0, 216.0], [192.0, 240.0], [186.0, 262.0]], 4.2, 0.85);
    ridge(&mut c, &[[182.0, 196.0], [205.0, 186.0]], 3.0, 0.75);
    ridge(&mut c, &[[252.0, 250.0], [264.0, 276.0], [254.0, 300.0]], 3.4, 0.65);

    // Small rubble pebbles and grass at the base.
    for (px, py, rx, ry, rot, dark) in [
        (112.0f32, 350.0f32, 19.0f32, 10.0f32, 0.08f32, false),
        (278.0, 350.0, 16.0, 8.5, -0.12, true),
    ] {
        c.ellipse(px, py, rx + 5.0, ry + 5.0, rot, OUTLINE, 1.0);
        c.ellipse(px, py, rx, ry, rot, if dark { ROCK_SHADOW } else { ROCK_MID }, 1.0);
        c.ellipse(px - rx * 0.15, py - ry * 0.28, rx * 0.62, ry * 0.45, rot, if dark { ROCK_MID } else { ROCK_LIGHT }, 0.95);
        c.ellipse(px - rx * 0.28, py - ry * 0.4, rx * 0.28, ry * 0.22, rot, ROCK_HI, 0.85);
    }
    draw_blade(&mut c, 78.0, 358.0, 5.5, 14.5, -0.65);
    draw_blade(&mut c, 92.0, 356.0, 6.0, 16.0, -0.25);
    draw_blade(&mut c, 292.0, 356.0, 6.0, 16.0, 0.35);
    draw_blade(&mut c, 305.0, 358.0, 5.2, 13.5, 0.7);

    sprite_from_canvas(SubstitutionKind::Rock, c)
}

// ---------------------------------------------------------------------------------------------
// Training dummy: wooden post/arms, straw torso with rope ties and bullseye, burlap sack head
// ---------------------------------------------------------------------------------------------

const DUMMY_WOOD_DEEP: [f32; 3] = rgb(82, 40, 18);
const DUMMY_WOOD_SHADOW: [f32; 3] = rgb(116, 62, 26);
const DUMMY_WOOD_MID: [f32; 3] = rgb(166, 94, 42);
const DUMMY_WOOD_LIGHT: [f32; 3] = rgb(208, 132, 62);
const DUMMY_WOOD_HI: [f32; 3] = rgb(238, 182, 104);
const DUMMY_WOOD_GRAIN: [f32; 3] = rgb(94, 46, 20);
const STRAW_DEEP: [f32; 3] = rgb(126, 78, 22);
const STRAW_SHADOW: [f32; 3] = rgb(178, 120, 36);
const STRAW_MID: [f32; 3] = rgb(224, 168, 62);
const STRAW_LIGHT: [f32; 3] = rgb(244, 204, 104);
const STRAW_HI: [f32; 3] = rgb(254, 232, 156);
const BURLAP_DEEP: [f32; 3] = rgb(112, 80, 48);
const BURLAP_SHADOW: [f32; 3] = rgb(164, 124, 80);
const BURLAP_MID: [f32; 3] = rgb(214, 178, 128);
const BURLAP_LIGHT: [f32; 3] = rgb(240, 216, 172);
const BURLAP_HI: [f32; 3] = rgb(252, 240, 212);
const ROPE_DARK: [f32; 3] = rgb(122, 80, 36);
const ROPE_MID: [f32; 3] = rgb(190, 140, 78);
const ROPE_LIGHT: [f32; 3] = rgb(230, 190, 124);
const TARGET_CREAM: [f32; 3] = rgb(246, 230, 190);
const TARGET_RED: [f32; 3] = rgb(208, 74, 44);
const TARGET_DEEP: [f32; 3] = rgb(142, 46, 28);

fn build_training_dummy() -> SubstitutionSprite {
    let mut c = Canvas::new(SIZE, SIZE);

    // --- Wooden post ------------------------------------------------------------------------
    for y in 84..342 {
        let yf = y as f32 + 0.5;
        for x in 150..234 {
            let xf = x as f32 + 0.5;
            let t = ((yf - 88.0) / 252.0).clamp(0.0, 1.0);
            let hw = 17.0 + 2.5 * t;
            let dx = xf - CX;
            if dx.abs() > hw + 10.0 {
                continue;
            }
            let mut sdf = dx.abs() - hw;
            if yf < 88.0 {
                sdf = sdf.max(88.0 - yf);
            }
            if yf > 340.0 {
                sdf = sdf.max(yf - 340.0);
            }
            let cov_out = (0.5 - (sdf - 6.5)).clamp(0.0, 1.0);
            if cov_out <= 0.0 {
                continue;
            }
            c.blend(x, y, OUTLINE, cov_out);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (dx / hw).clamp(-1.3, 1.3);
            let aa = |b: f32| -> f32 { ((s - b) / 0.05 + 0.5).clamp(0.0, 1.0) };
            let mut col = DUMMY_WOOD_MID;
            col = mix_rgb(col, DUMMY_WOOD_LIGHT, 1.0 - aa(-0.3));
            col = mix_rgb(col, DUMMY_WOOD_HI, (1.0 - aa(-0.68)) * 0.9);
            col = mix_rgb(col, DUMMY_WOOD_SHADOW, aa(0.28));
            col = mix_rgb(col, DUMMY_WOOD_DEEP, aa(0.72));
            if yf > 326.0 {
                col = mix_rgb(col, DUMMY_WOOD_DEEP, ((yf - 326.0) / 12.0).clamp(0.0, 1.0) * 0.5);
            }
            c.blend(x, y, col, cov);
        }
    }

    // --- Base slab --------------------------------------------------------------------------
    let base_pts = [[116.0f32, 334.0], [268.0, 334.0], [282.0, 358.0], [102.0, 358.0]];
    fill_polygon(&mut c, &base_pts, 6.0, |x, y, _| {
        let sy = ((y - 334.0) / 24.0).clamp(0.0, 1.0);
        let sx = ((x - 102.0) / 180.0).clamp(0.0, 1.0);
        let mut col = if sy < 0.3 { DUMMY_WOOD_LIGHT } else { DUMMY_WOOD_MID };
        if sy < 0.14 && sx < 0.55 {
            col = mix_rgb(col, DUMMY_WOOD_HI, 0.75);
        }
        if sy > 0.7 {
            col = mix_rgb(col, DUMMY_WOOD_SHADOW, ((sy - 0.68) / 0.2).clamp(0.0, 1.0) * 0.85);
        }
        if sx > 0.78 {
            col = mix_rgb(col, DUMMY_WOOD_SHADOW, ((sx - 0.76) / 0.16).clamp(0.0, 1.0) * 0.6);
        }
        if sy > 0.44 && sy < 0.54 {
            col = mix_rgb(col, DUMMY_WOOD_GRAIN, 0.65);
        }
        col
    });

    // --- Crossbar arms (behind the straw torso) --------------------------------------------
    let (bar_y, bar_x0, bar_x1) = (208.0f32, 72.0f32, 312.0f32);
    c.line(bar_x0, bar_y, bar_x1, bar_y, 31.0, OUTLINE, 1.0);
    c.line(bar_x0, bar_y, bar_x1, bar_y, 21.0, DUMMY_WOOD_MID, 1.0);
    c.line(bar_x0, bar_y - 5.5, bar_x1, bar_y - 5.5, 7.0, DUMMY_WOOD_LIGHT, 0.95);
    c.line(bar_x0, bar_y - 7.0, bar_x1, bar_y - 7.0, 3.0, DUMMY_WOOD_HI, 0.85);
    c.line(bar_x0, bar_y + 6.5, bar_x1, bar_y + 6.5, 6.0, DUMMY_WOOD_SHADOW, 0.9);
    c.line(90.0, bar_y, 122.0, bar_y, 2.8, DUMMY_WOOD_GRAIN, 0.7);
    c.line(262.0, bar_y + 1.0, 296.0, bar_y + 1.0, 2.8, DUMMY_WOOD_GRAIN, 0.7);

    // --- Straw strands hanging from the bottom of the torso (drawn behind the bundle) -------
    for (sx, ex, ey) in [
        (142.0f32, 134.0f32, 304.0f32),
        (160.0, 156.0, 310.0),
        (178.0, 176.0, 307.0),
        (196.0, 198.0, 311.0),
        (214.0, 216.0, 308.0),
        (230.0, 234.0, 309.0),
        (246.0, 252.0, 303.0),
    ] {
        c.line(sx, 264.0, ex, ey, 11.0, OUTLINE, 1.0);
        c.line(sx, 264.0, ex, ey, 5.5, STRAW_MID, 1.0);
        c.line(sx - 1.0, 264.0, ex - 1.0, ey, 2.0, STRAW_LIGHT, 0.85);
    }

    // --- Straw torso: plump superellipse bundle with cel-shaded straw bands and rope ties ----
    let (tcx, tcy, trx, try_) = (192.0f32, 228.0f32, 66.0f32, 62.0f32);
    let p = 2.7f32;
    for y in 156..300 {
        let yf = y as f32 + 0.5;
        for x in 116..268 {
            let xf = x as f32 + 0.5;
            let dx = xf - tcx;
            let dy = yf - tcy;
            let q = ((dx.abs() / trx).powf(p) + (dy.abs() / try_).powf(p)).powf(1.0 / p);
            let sdf = (q - 1.0) * try_;
            let cov_out = (0.5 - (sdf - 6.5)).clamp(0.0, 1.0);
            if cov_out <= 0.0 {
                continue;
            }
            c.blend(x, y, OUTLINE, cov_out);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (dx / trx).clamp(-1.3, 1.3);
            let aa = |b: f32| -> f32 { ((s - b) / 0.05 + 0.5).clamp(0.0, 1.0) };
            let mut col = STRAW_MID;
            col = mix_rgb(col, STRAW_LIGHT, 1.0 - aa(-0.32));
            col = mix_rgb(col, STRAW_HI, (1.0 - aa(-0.70)) * 0.9);
            col = mix_rgb(col, STRAW_SHADOW, aa(0.30));
            col = mix_rgb(col, STRAW_DEEP, aa(0.74));

            // Vertical straw strand strokes (slightly wavy).
            let strand = (dx / 13.0).round() * 13.0 + 2.0 * (yf * 0.055).sin();
            if (dx - strand).abs() < 1.2 {
                col = mix_rgb(col, STRAW_DEEP, 0.3);
            }

            // Hard cast shadow under the head / neck.
            let cast = (dx / 58.0).powi(2) + ((yf - 184.0) / 20.0).powi(2);
            if cast < 1.0 {
                let k = ((1.0 - cast.sqrt()) * 12.0 + 0.2).clamp(0.0, 1.0);
                col = mix_rgb(col, STRAW_SHADOW, k * 0.75);
            }
            // Base shadow of the bundle.
            if yf > 272.0 {
                col = mix_rgb(col, STRAW_SHADOW, ((yf - 272.0) / 18.0).clamp(0.0, 1.0) * 0.75);
            }

            // Rope ties.
            let mut in_rope = 0.0f32;
            let mut rope_edge = 1.0f32;
            for (ry0, ry1) in [(186.0f32, 198.0f32), (262.0, 274.0)] {
                if yf >= ry0 - 0.5 && yf <= ry1 + 0.5 {
                    let k = ((yf - ry0) + 0.5).clamp(0.0, 1.0) * ((ry1 - yf) + 0.5).clamp(0.0, 1.0);
                    if k > in_rope {
                        in_rope = k;
                        rope_edge = ((yf - ry0).min(ry1 - yf) / 2.2).clamp(0.0, 1.0);
                    }
                }
            }
            if in_rope > 0.0 {
                let twist = ((xf + yf * 0.85) * 0.22).sin();
                let mut rcol = ROPE_MID;
                if s < -0.35 {
                    rcol = mix_rgb(rcol, ROPE_LIGHT, 0.75);
                }
                if s > 0.35 {
                    rcol = mix_rgb(rcol, ROPE_DARK, 0.75);
                }
                if twist > 0.25 {
                    rcol = mix_rgb(rcol, ROPE_DARK, 0.55);
                }
                if twist < -0.55 {
                    rcol = mix_rgb(rcol, ROPE_LIGHT, 0.45);
                }
                if rope_edge < 1.0 {
                    rcol = mix_rgb(rcol, OUTLINE, (1.0 - rope_edge) * 0.95);
                }
                col = mix_rgb(col, rcol, in_rope);
            }
            c.blend(x, y, col, cov);
        }
    }

    // --- Painted bullseye on the straw chest ------------------------------------------------
    let (tgx, tgy) = (192.0f32, 230.0f32);
    for y in 198..262 {
        let yf = y as f32 + 0.5;
        for x in 160..224 {
            let xf = x as f32 + 0.5;
            let dx = xf - tgx;
            let dy = yf - tgy;
            let r = (dx * dx + dy * dy).sqrt();
            if r > 29.0 {
                continue;
            }
            let cov = (28.5 - r + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let (mut col, shade) = if r > 23.5 {
                (TARGET_CREAM, BURLAP_SHADOW)
            } else if r > 15.5 {
                (TARGET_RED, TARGET_DEEP)
            } else if r > 7.5 {
                (TARGET_CREAM, BURLAP_SHADOW)
            } else {
                (TARGET_RED, TARGET_DEEP)
            };
            if dx * 0.62 + dy * 0.74 > 11.0 {
                col = mix_rgb(col, shade, 0.35);
            }
            let rim = ((r - 27.2) / 1.2).clamp(0.0, 1.0);
            if rim > 0.0 {
                col = mix_rgb(col, OUTLINE, rim * 0.55);
            }
            c.blend(x, y, col, cov);
        }
    }

    // --- Burlap sack head with stitched eyes and mouth --------------------------------------
    let (hcx, hcy, hrx, hry) = (192.0f32, 128.0f32, 48.0f32, 44.0f32);
    for y in 76..180 {
        let yf = y as f32 + 0.5;
        for x in 136..248 {
            let xf = x as f32 + 0.5;
            let dx = xf - hcx;
            let dy = yf - hcy;
            let q = ((dx / hrx).powi(2) + (dy / hry).powi(2)).sqrt();
            let sdf = (q - 1.0) * hry;
            let cov_out = (0.5 - (sdf - 6.5)).clamp(0.0, 1.0);
            if cov_out <= 0.0 {
                continue;
            }
            c.blend(x, y, OUTLINE, cov_out);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (dx / hrx).clamp(-1.3, 1.3);
            let aa = |b: f32| -> f32 { ((s - b) / 0.05 + 0.5).clamp(0.0, 1.0) };
            let mut col = BURLAP_MID;
            col = mix_rgb(col, BURLAP_LIGHT, 1.0 - aa(-0.28));
            col = mix_rgb(col, BURLAP_HI, (1.0 - aa(-0.68)) * 0.85);
            col = mix_rgb(col, BURLAP_SHADOW, aa(0.30));
            col = mix_rgb(col, BURLAP_DEEP, aa(0.75));
            if dy > 12.0 {
                col = mix_rgb(col, BURLAP_SHADOW, ((dy - 12.0) / 14.0).clamp(0.0, 1.0) * 0.55);
            }
            // Woven burlap cross-hatch (very subtle).
            let weave = (xf * 0.55).sin() * (yf * 0.55).sin();
            if weave > 0.55 {
                col = mix_rgb(col, BURLAP_SHADOW, 0.2);
            }
            c.blend(x, y, col, cov);
        }
    }
    // Stitched X eyes and a sewn-shut mouth.
    for ex in [174.0f32, 210.0] {
        c.line(ex - 6.0, 121.0, ex + 6.0, 134.0, 5.0, OUTLINE, 1.0);
        c.line(ex + 6.0, 121.0, ex - 6.0, 134.0, 5.0, OUTLINE, 1.0);
    }
    c.line(177.0, 150.0, 207.0, 150.0, 4.6, OUTLINE, 1.0);
    for sx in [183.0f32, 192.0, 201.0] {
        c.line(sx, 145.0, sx, 156.0, 3.6, OUTLINE, 1.0);
    }

    // --- Thick rope collar tying the head to the torso --------------------------------------
    c.rounded_rect(145.0, 156.0, 94.0, 26.0, 11.0, OUTLINE, 1.0);
    c.rounded_rect(151.0, 162.0, 82.0, 14.0, 6.0, ROPE_MID, 1.0);
    c.rounded_rect(154.0, 163.0, 68.0, 4.0, 2.0, ROPE_LIGHT, 0.85);
    for tx in [165.0f32, 177.0, 189.0, 201.0, 213.0, 225.0] {
        c.line(tx, 163.0, tx - 5.0, 175.0, 3.0, ROPE_DARK, 0.85);
    }

    sprite_from_canvas(SubstitutionKind::TrainingDummy, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px_of(s: &SubstitutionSprite, x: usize, y: usize) -> [f32; 4] {
        s.canvas.px[y * s.width as usize + x]
    }

    #[test]
    fn log_sprite_has_visible_opaque_body_and_transparent_corners() {
        let s = LogSprite::build();
        assert_eq!(s.kind, SubstitutionKind::Log);
        let w = s.width as usize;
        let px = |x: usize, y: usize| px_of(&s, x, y);
        // Center of the trunk is opaque.
        let center = px(192, 230);
        assert!(center[3] > 0.98, "trunk alpha {}", center[3]);
        assert!(center[0] > center[2], "trunk should be warm orange-brown");
        // Corners are transparent.
        assert_eq!(px(2, 2)[3], 0.0);
        assert_eq!(px(w - 3, 2)[3], 0.0);
        // The cut face is lighter than the lower trunk.
        let face = px(180, 98);
        let trunk = px(192, 330);
        assert!(face[0] + face[1] + face[2] > trunk[0] + trunk[1] + trunk[2]);
        // The left trunk edge at mid height starts with a dark ink outline followed by the
        // bright lit wood band.
        let mut x0 = 0;
        while x0 < w && px(x0, 210)[3] < 0.9 {
            x0 += 1;
        }
        let edge = px(x0 + 1, 210);
        assert!(x0 > 60 && x0 < 160, "outline x={x0}");
        assert!(edge[3] > 0.9 && edge[0] < 0.3 && edge[1] < 0.25, "expected dark outline, got {edge:?}");
        let lit = px(x0 + 14, 210);
        assert!(lit[0] > 0.8 && lit[1] > 0.45, "expected bright cel highlight, got {lit:?}");
    }

    #[test]
    fn substitution_kind_indices_labels_descriptions_and_defaults() {
        assert_eq!(SubstitutionKind::default(), SubstitutionKind::Log);
        assert_eq!(SubstitutionKind::Log.index(), 0);
        assert_eq!(SubstitutionKind::ALL.len(), 5);
        for (i, kind) in SubstitutionKind::ALL.iter().copied().enumerate() {
            assert_eq!(kind.index() as usize, i, "ALL order must match index()");
            assert_eq!(SubstitutionKind::from_u8(kind.index()), kind);
            assert!(!kind.label().trim().is_empty(), "{kind:?} needs a label");
            assert!(!kind.description().trim().is_empty(), "{kind:?} needs a description");
        }
        // Unknown byte values fall back to the default log.
        assert_eq!(SubstitutionKind::from_u8(255), SubstitutionKind::Log);
        assert_eq!(SubstitutionKind::from_u8(99), SubstitutionKind::Log);
        // Labels are unique so menus can distinguish every kind.
        for (i, a) in SubstitutionKind::ALL.iter().enumerate() {
            for b in &SubstitutionKind::ALL[i + 1..] {
                assert_ne!(a.label(), b.label());
                assert_ne!(a.description(), b.description());
            }
        }
    }

    #[test]
    fn every_kind_builds_the_same_canvas_contract_and_distinct_art() {
        let mut rendered = Vec::new();
        for kind in SubstitutionKind::ALL {
            let s = SubstitutionSprite::build_kind(kind);
            assert_eq!(s.kind, kind, "{kind:?} sprite must remember its kind");
            assert_eq!(s.width, 384, "{kind:?} width");
            assert_eq!(s.height, 384, "{kind:?} height");
            assert_eq!(s.canvas.w, 384);
            assert_eq!(s.canvas.h, 384);
            assert_eq!(s.anchor, [192.0, 362.0], "{kind:?} anchor must stay bottom-center");
            for (x, y) in [(2, 2), (381, 2), (2, 381), (381, 381)] {
                assert_eq!(px_of(&s, x, y)[3], 0.0, "{kind:?} corner ({x},{y}) should be transparent");
            }
            let opaque = s.canvas.px.iter().filter(|p| p[3] > 0.9).count();
            assert!(opaque > 12_000, "{kind:?} body too sparse: {opaque} opaque pixels");
            let rgba = s.to_rgba8();
            assert_eq!(rgba.len(), 384 * 384 * 4, "{kind:?} RGBA byte length");
            rendered.push((kind, rgba));
        }
        for i in 0..rendered.len() {
            for j in i + 1..rendered.len() {
                assert_ne!(
                    rendered[i].1, rendered[j].1,
                    "{:?} and {:?} must render different art",
                    rendered[i].0, rendered[j].0
                );
            }
        }
    }

    #[test]
    fn barrel_sprite_has_oak_body_steel_hoops_and_pale_lid() {
        let s = SubstitutionSprite::build_kind(SubstitutionKind::Barrel);
        let px = |x: usize, y: usize| px_of(&s, x, y);
        // Oak body between the hoops is opaque warm brown.
        let wood = px(192, 230);
        assert!(wood[3] > 0.98, "barrel wood alpha {}", wood[3]);
        assert!(wood[0] > wood[1] && wood[1] > wood[2], "barrel wood should be warm orange-brown: {wood:?}");
        // Steel hoop pixel is opaque and noticeably cooler/bluer than the wood.
        let hoop = px(192, 153);
        assert!(hoop[3] > 0.98, "hoop alpha {}", hoop[3]);
        assert!(hoop[2] > hoop[0] && hoop[2] > hoop[0] + 0.08, "hoop should be cool steel grey: {hoop:?}");
        // The top lid is lighter than the shaded lower body.
        let lid = px(180, 98);
        let lower = px(192, 330);
        assert!(lid[3] > 0.98, "lid alpha {}", lid[3]);
        assert!(lid[0] + lid[1] + lid[2] > lower[0] + lower[1] + lower[2] + 0.2, "lid {lid:?} vs lower {lower:?}");
        // Left edge at mid height: dark ink outline then bright cel highlight.
        let mut x0 = 0;
        while x0 < s.width as usize && px(x0, 230)[3] < 0.9 {
            x0 += 1;
        }
        let edge = px(x0 + 1, 230);
        assert!(x0 > 50 && x0 < 120, "barrel outline x={x0}");
        assert!(edge[3] > 0.9 && edge[0] < 0.3 && edge[1] < 0.25, "expected dark outline, got {edge:?}");
        let lit = px(x0 + 14, 230);
        assert!(lit[0] > 0.8 && lit[1] > 0.45, "expected bright stave highlight, got {lit:?}");
    }

    #[test]
    fn crate_sprite_has_plank_face_x_brace_and_shaded_faces() {
        let s = SubstitutionSprite::build_kind(SubstitutionKind::Crate);
        let px = |x: usize, y: usize| px_of(&s, x, y);
        // Exposed recessed front panel is opaque warm wood.
        let panel = px(128, 235);
        assert!(panel[3] > 0.98, "crate panel alpha {}", panel[3]);
        assert!(panel[0] > panel[1] && panel[1] > panel[2], "front wood should be warm brown: {panel:?}");
        // Centre of the X brace is brighter than the recessed panel behind it.
        let brace = px(182, 250);
        assert!(brace[3] > 0.98, "brace alpha {}", brace[3]);
        assert!(
            brace[0] + brace[1] > panel[0] + panel[1] + 0.15,
            "brace {brace:?} should be lit lighter than panel {panel:?}"
        );
        // Top face is lit; right side face is darker than the front.
        let top = px(190, 128);
        let side = px(296, 250);
        let lum = |c: [f32; 4]| c[0] + c[1] + c[2];
        assert!(top[3] > 0.98 && side[3] > 0.98, "top/side alpha {} / {}", top[3], side[3]);
        assert!(lum(top) > lum(panel) + 0.1, "top face {top:?} should be brighter than front {panel:?}");
        assert!(lum(side) < lum(panel) - 0.15, "side face {side:?} should be darker than front {panel:?}");
        // Left edge at y=280: dark ink outline followed by front frame wood.
        let mut x0 = 0;
        while x0 < s.width as usize && px(x0, 280)[3] < 0.9 {
            x0 += 1;
        }
        let edge = px(x0 + 1, 280);
        assert!(x0 > 60 && x0 < 120, "crate outline x={x0}");
        assert!(edge[3] > 0.9 && edge[0] < 0.3 && edge[1] < 0.25, "expected dark outline, got {edge:?}");
        let lit = px(x0 + 10, 280);
        assert!(lit[0] > lit[2] + 0.25, "expected warm wood fill after outline, got {lit:?}");
    }

    #[test]
    fn rock_sprite_has_grey_cel_planes_moss_and_dark_base() {
        let s = SubstitutionSprite::build_kind(SubstitutionKind::Rock);
        let px = |x: usize, y: usize| px_of(&s, x, y);
        // Lit mid plane is opaque cool grey.
        let lit = px(132, 200);
        assert!(lit[3] > 0.98, "rock alpha {}", lit[3]);
        assert!(lit[2] > lit[0] && lit[0] > 0.45 && lit[1] > 0.45, "rock should be cool grey: {lit:?}");
        // Lower-right in the cast shadow is darker than the lit plane.
        let deep = px(236, 320);
        assert!(deep[3] > 0.98, "rock shadow alpha {}", deep[3]);
        let lum = |c: [f32; 4]| c[0] + c[1] + c[2];
        assert!(lum(lit) > lum(deep) + 0.4, "lit {lit:?} should be much lighter than deep shadow {deep:?}");
        // Moss patch on the shoulder is green.
        let moss = px(142, 174);
        assert!(moss[3] > 0.98, "moss alpha {}", moss[3]);
        assert!(moss[1] > moss[0] && moss[1] > moss[2], "moss should be green: {moss:?}");
        // Left edge at y=250: dark ink outline then grey rock fill.
        let mut x0 = 0;
        while x0 < s.width as usize && px(x0, 250)[3] < 0.9 {
            x0 += 1;
        }
        let edge = px(x0 + 1, 250);
        assert!(x0 > 50 && x0 < 110, "rock outline x={x0}");
        assert!(edge[3] > 0.9 && edge[0] < 0.3 && edge[1] < 0.25, "expected dark outline, got {edge:?}");
        let fill = px(x0 + 10, 250);
        assert!(fill[3] > 0.9 && fill[2] >= fill[0], "expected grey rock fill, got {fill:?}");
    }

    #[test]
    fn training_dummy_sprite_has_straw_torso_bullseye_burlap_head_and_rope() {
        let s = SubstitutionSprite::build_kind(SubstitutionKind::TrainingDummy);
        let px = |x: usize, y: usize| px_of(&s, x, y);
        // Straw torso is opaque golden yellow.
        let straw = px(140, 240);
        assert!(straw[3] > 0.98, "straw alpha {}", straw[3]);
        assert!(straw[0] > 0.8 && straw[1] > 0.6 && straw[0] > straw[1] && straw[1] > straw[2], "straw should be golden: {straw:?}");
        // Bullseye centre is painted red.
        let bull = px(192, 230);
        assert!(bull[3] > 0.98, "bullseye alpha {}", bull[3]);
        assert!(bull[0] > bull[1] * 1.6 && bull[0] > bull[2] * 1.6, "bullseye centre should be red: {bull:?}");
        // Burlap head is opaque warm beige.
        let head = px(192, 110);
        assert!(head[3] > 0.98, "head alpha {}", head[3]);
        assert!(head[0] > head[1] && head[1] > head[2], "burlap should be warm beige: {head:?}");
        // Neck rope is opaque rope-brown.
        let rope = px(192, 170);
        assert!(rope[3] > 0.98, "rope alpha {}", rope[3]);
        assert!(rope[0] > rope[1] && rope[1] > rope[2], "rope should be tan brown: {rope:?}");
        // Left torso edge at y=240: dark ink outline then lit straw fill.
        let mut x0 = 0;
        while x0 < s.width as usize && px(x0, 240)[3] < 0.9 {
            x0 += 1;
        }
        let edge = px(x0 + 1, 240);
        assert!(x0 > 100 && x0 < 160, "dummy outline x={x0}");
        assert!(edge[3] > 0.9 && edge[0] < 0.3 && edge[1] < 0.25, "expected dark outline, got {edge:?}");
        let lit = px(x0 + 14, 240);
        assert!(lit[0] > 0.8 && lit[1] > 0.6 && lit[2] < 0.7, "expected bright straw highlight, got {lit:?}");
    }
}
