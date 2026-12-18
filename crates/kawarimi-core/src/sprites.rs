//! Procedurally drawn sprites. The substitution log is painted from signed-distance shapes and
//! gradients at startup, so the app ships no bitmap assets.

use crate::draw::{Canvas, mix_rgb, noise2};

pub struct LogSprite {
    pub canvas: Canvas,
    pub width: u32,
    pub height: u32,
    /// Anchor point inside the sprite (bottom center, where the log meets the ground).
    pub anchor: [f32; 2],
}

fn hex(rgb: [u8; 3]) -> [f32; 3] {
    [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0]
}

fn round_box_sdf(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

impl LogSprite {
    pub fn build() -> Self {
        let size = 384usize;
        let mut c = Canvas::new(size, size);

        // Palette.
        let outline = hex([37, 21, 11]);
        let bark_dark = hex([62, 36, 18]);
        let bark_mid = hex([132, 78, 36]);
        let bark_light = hex([203, 140, 77]);
        let bark_spec = hex([236, 186, 120]);
        let face_light = hex([246, 216, 166]);
        let face_dark = hex([154, 100, 56]);
        let leaf_dark = hex([38, 92, 54]);
        let leaf_mid = hex([88, 176, 92]);
        let leaf_light = hex([158, 222, 134]);

        // --- Side branch stubs (behind the trunk) -------------------------------------------
        // Right stub (pointing right).
        c.rounded_rect(246.0 - 5.0, 142.0 - 5.0, 66.0 + 10.0, 30.0 + 10.0, 17.0, outline, 1.0);
        c.rounded_rect(246.0, 142.0, 60.0, 30.0, 12.0, bark_mid, 1.0);
        c.rounded_rect(248.0, 144.0, 54.0, 10.0, 6.0, bark_light, 0.8);
        c.rounded_rect(248.0, 164.0, 54.0, 7.0, 4.0, bark_dark, 0.6);
        c.ellipse(305.0, 157.0, 9.0, 15.0, 0.0, outline, 1.0);
        c.ellipse(305.0, 157.0, 6.2, 11.5, 0.0, face_light, 1.0);
        c.ellipse(305.0, 157.0, 3.4, 6.5, 0.0, face_dark, 0.65);

        // Left stub (pointing left, slightly downward).
        c.rounded_rect(70.0 - 5.0, 224.0 - 5.0, 72.0 + 10.0, 28.0 + 10.0, 16.0, outline, 1.0);
        c.rounded_rect(70.0, 224.0, 72.0, 28.0, 11.0, bark_mid, 1.0);
        c.rounded_rect(72.0, 226.0, 66.0, 9.0, 5.0, bark_light, 0.75);
        c.rounded_rect(72.0, 245.0, 66.0, 6.0, 3.0, bark_dark, 0.6);
        c.ellipse(72.0, 238.0, 8.5, 13.5, 0.0, outline, 1.0);
        c.ellipse(72.0, 238.0, 5.8, 10.2, 0.0, face_light, 1.0);
        c.ellipse(72.0, 238.0, 3.0, 5.5, 0.0, face_dark, 0.65);

        // --- Main trunk -------------------------------------------------------------------
        let (cx, cy) = (192.0f32, 218.0f32);
        let hh = 130.0f32;
        let hw_base = 68.0f32;
        let y_top = cy - hh; // 88
        let y_bot = cy + hh; // 348
        let bulge_at = |y: f32| -> f32 {
            let t = ((y - y_top) / (y_bot - y_top)).clamp(0.0, 1.0);
            9.0 * (std::f32::consts::PI * t).sin()
        };
        for y in 0..size {
            let fy = y as f32 + 0.5;
            for x in 0..size {
                let fx = x as f32 + 0.5;
                let dx = fx - cx;
                if dx.abs() > 105.0 || fy < y_top - 12.0 || fy > y_bot + 12.0 {
                    continue;
                }
                let hw = hw_base + bulge_at(fy);
                // Slightly irregular bark edge.
                let wobble = 2.2 * ((fy * 0.11).sin() + 0.5 * (fy * 0.27 + 1.3).sin());
                let sdf = round_box_sdf(dx, fy - cy, hw + wobble, hh, 24.0);
                let cov_outline = (0.5 - (sdf - 5.0)).clamp(0.0, 1.0);
                if cov_outline <= 0.0 {
                    continue;
                }
                let cov_fill = (0.5 - sdf).clamp(0.0, 1.0);
                c.blend(x, y, outline, cov_outline);
                if cov_fill <= 0.0 {
                    continue;
                }
                // Lit from the upper left: brightness peaks around 30% across the trunk.
                let u = ((dx + hw) / (2.0 * hw)).clamp(0.0, 1.0);
                let mut col = if u < 0.32 {
                    mix_rgb(bark_dark, bark_light, (u / 0.32).powf(0.75))
                } else {
                    mix_rgb(bark_light, bark_dark, ((u - 0.32) / 0.68).powf(1.15))
                };
                // Specular band.
                let spec = (-((u - 0.24) / 0.085).powi(2)).exp() * 0.55;
                col = mix_rgb(col, bark_spec, spec);
                // Vertical bark grain.
                let g1 = noise2(fx * 0.17 + 3.1, fy * 0.028);
                let ridge = ((fx * 0.34 + 6.0 * (fy * 0.03).sin() + g1 * 3.0).sin() * 0.5 + 0.5).powf(3.0);
                let g2 = noise2(fx * 0.09 + 11.0, fy * 0.06 + 2.0);
                let grain = (ridge * 0.55 + smoothstep_f(0.55, 0.95, g2) * 0.45).clamp(0.0, 1.0);
                col = mix_rgb(col, bark_dark, grain * 0.42);
                // Light flecks in the bright side.
                if g1 < 0.28 && u < 0.6 {
                    col = mix_rgb(col, bark_spec, (0.28 - g1) * 1.1 * 0.35);
                }
                c.blend(x, y, col, cov_fill);
            }
        }

        // Knots on the trunk.
        let knot = |c: &mut Canvas, kx: f32, ky: f32, rx: f32, ry: f32, rot: f32| {
            c.ellipse(kx, ky, rx + 4.0, ry + 4.0, rot, bark_dark, 0.55);
            c.ellipse(kx, ky, rx, ry, rot, hex([76, 44, 22]), 0.95);
            c.ellipse(kx + 1.0, ky + 1.0, rx * 0.6, ry * 0.6, rot, hex([50, 29, 14]), 0.95);
            c.ellipse(kx - rx * 0.25, ky - ry * 0.25, rx * 0.22, ry * 0.3, rot, bark_light, 0.55);
        };
        knot(&mut c, 158.0, 190.0, 12.0, 19.0, -0.15);
        knot(&mut c, 226.0, 276.0, 10.5, 16.0, 0.2);
        // A little bark scar line.
        c.line(206.0, 132.0, 216.0, 160.0, 2.5, bark_dark, 0.45);
        c.line(216.0, 160.0, 208.0, 178.0, 2.0, bark_dark, 0.4);

        // --- Top cut face -----------------------------------------------------------------
        let face_cx = 192.0f32;
        let face_cy = 92.0f32;
        let face_rx = 69.0f32;
        let face_ry = 23.0f32;
        // Outline ring + face with radial rings.
        c.ellipse(face_cx, face_cy, face_rx + 4.5, face_ry + 3.5, 0.0, outline, 1.0);
        for y in 0..size {
            let fy = y as f32 + 0.5;
            let dy = (fy - face_cy) / face_ry;
            if dy.abs() > 1.05 {
                continue;
            }
            for x in 0..size {
                let fx = x as f32 + 0.5;
                let dx = (fx - face_cx) / face_rx;
                let q = (dx * dx + dy * dy).sqrt();
                let sdf = (q - 1.0) * face_ry.min(face_rx);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                // Warm top-left light across the cut face.
                let lit = (0.55 - 0.35 * dx - 0.25 * dy).clamp(0.0, 1.0);
                let mut col = mix_rgb(face_dark, face_light, lit.powf(0.8));
                // Growth rings.
                let rings = [0.24f32, 0.46, 0.68, 0.86];
                for (i, &rr) in rings.iter().enumerate() {
                    let w = 0.035 + 0.008 * i as f32;
                    let band = 1.0 - smoothstep_f(w * 0.35, w, (q - rr).abs());
                    col = mix_rgb(col, face_dark, band * 0.55);
                }
                // Slight rim darkening.
                col = mix_rgb(col, face_dark, smoothstep_f(0.82, 1.0, q) * 0.55);
                c.blend(x, y, col, cov);
            }
        }
        // Crack lines and a small highlight on the face.
        c.line(face_cx + 2.0, face_cy + 1.0, face_cx + 38.0, face_cy + 13.0, 2.2, face_dark, 0.75);
        c.line(face_cx + 2.0, face_cy + 1.0, face_cx - 28.0, face_cy - 12.0, 1.8, face_dark, 0.55);
        c.ellipse(face_cx - 20.0, face_cy - 8.0, 16.0, 5.0, -0.25, [1.0, 0.95, 0.82], 0.28);

        // --- Sprout with two leaves -------------------------------------------------------
        let stem_pts = [(236.0, 82.0), (250.0, 64.0), (264.0, 48.0), (276.0, 40.0)];
        for w in stem_pts.windows(2) {
            c.line(w[0].0, w[0].1, w[1].0, w[1].1, 9.0, outline, 1.0);
        }
        for w in stem_pts.windows(2) {
            c.line(w[0].0, w[0].1, w[1].0, w[1].1, 4.2, leaf_mid, 1.0);
        }
        // Leaves (drawn as rotated ellipses with outline + vein).
        let leaf = |c: &mut Canvas, lx: f32, ly: f32, rx: f32, ry: f32, rot: f32| {
            c.ellipse(lx, ly, rx + 4.0, ry + 4.0, rot, outline, 1.0);
            c.ellipse(lx, ly, rx, ry, rot, leaf_mid, 1.0);
            c.ellipse(lx - rx * 0.15, ly - ry * 0.25, rx * 0.62, ry * 0.52, rot, leaf_light, 0.75);
            let (s, co) = rot.sin_cos();
            let tipx = lx + (rx - 4.0) * co;
            let tipy = ly + (rx - 4.0) * s;
            let tailx = lx - (rx - 4.0) * co;
            let taily = ly - (rx - 4.0) * s;
            c.line(tailx, taily, tipx, tipy, 2.0, leaf_dark, 0.65);
        };
        leaf(&mut c, 292.0, 34.0, 25.0, 10.0, -0.55);
        leaf(&mut c, 254.0, 30.0, 20.0, 8.5, -1.25);
        // Tiny sprout at the bottom left of the trunk (grass tuft).
        leaf(&mut c, 116.0, 356.0, 19.0, 7.0, -2.65);
        leaf(&mut c, 102.0, 354.0, 15.0, 6.0, 2.85);
        leaf(&mut c, 268.0, 356.0, 17.0, 6.5, -0.45);

        // Slight color grade: warm the whole sprite a touch (keeps alpha).
        for p in &mut c.px {
            // Already premultiplied; gently lift contrast by scaling rgb only.
            p[0] = (p[0] * 1.02).min(p[3]);
            p[1] = (p[1] * 1.0).min(p[3]);
            p[2] = (p[2] * 0.97).min(p[3]);
        }

        Self { canvas: c, width: size as u32, height: size as u32, anchor: [192.0, 356.0] }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        self.canvas.to_rgba8()
    }
}

#[inline]
fn smoothstep_f(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
        let center = px(192, 220);
        assert!(center[3] > 0.98, "trunk alpha {}", center[3]);
        assert!(center[0] > center[2], "trunk should be warm brown");
        // Corners are transparent.
        assert_eq!(px(2, 2)[3], 0.0);
        assert_eq!(px(w - 3, 2)[3], 0.0);
        // The cut face is lighter than the lower trunk.
        let face = px(192, 92);
        let trunk = px(192, 300);
        assert!(face[0] + face[1] + face[2] > trunk[0] + trunk[1] + trunk[2]);
    }
}
