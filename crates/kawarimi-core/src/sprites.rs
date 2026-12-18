//! Procedurally drawn sprites. The substitution log is painted in a cel-shaded anime style
//! (flat tones, hard shadow shapes, bold ink outline, bright leaves) at startup, so the app
//! ships no bitmap assets.

use crate::draw::{Canvas, mix_rgb};

pub struct LogSprite {
    pub canvas: Canvas,
    pub width: u32,
    pub height: u32,
    /// Anchor point inside the sprite (bottom center, where the log meets the ground).
    pub anchor: [f32; 2],
}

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

impl LogSprite {
    pub fn build() -> Self {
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

        Self { canvas: c, width: SIZE as u32, height: SIZE as u32, anchor: [192.0, 362.0] }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        self.canvas.to_rgba8()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_sprite_has_visible_opaque_body_and_transparent_corners() {
        let s = LogSprite::build();
        let w = s.width as usize;
        let px = |x: usize, y: usize| s.canvas.px[y * w + x];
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
}
