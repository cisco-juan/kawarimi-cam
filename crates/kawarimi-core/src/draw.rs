//! A small premultiplied-alpha raster canvas with SDF antialiased primitives.
//! Used for procedural sprites (the substitution log) and effect layers (smoke, flash, shockwave).

use crate::frame::{RgbFrame, smoothstep};

/// RGBA canvas with premultiplied alpha; components are 0..1 floats.
#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![[0.0; 4]; w * h] }
    }

    pub fn clear(&mut self) {
        for p in &mut self.px {
            *p = [0.0; 4];
        }
    }

    #[inline]
    pub fn blend(&mut self, x: usize, y: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[y * self.w + x];
        let inv = 1.0 - a;
        p[0] = p[0] * inv + rgb[0] * a;
        p[1] = p[1] * inv + rgb[1] * a;
        p[2] = p[2] * inv + rgb[2] * a;
        p[3] = p[3] * inv + a;
    }

    /// Rotate a color's hue-free channels? Kept simple: callers pass final RGB.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, rgb: [f32; 3], a: f32) {
        if r <= 0.0 {
            return;
        }
        let x0 = (cx - r - 2.0).floor().max(0.0) as usize;
        let x1 = (cx + r + 2.0).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - r - 2.0).floor().max(0.0) as usize;
        let y1 = (cy + r + 2.0).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + r < 0.0 || cy + r < 0.0 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt() - r;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Soft-edged ellipse with an optional rotation (radians).
    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, rgb: [f32; 3], a: f32) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let ext = rx.max(ry) + 2.0;
        let x0 = (cx - ext).floor().max(0.0) as usize;
        let x1 = (cx + ext).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - ext).floor().max(0.0) as usize;
        let y1 = (cy + ext).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + ext < 0.0 || cy + ext < 0.0 {
            return;
        }
        let (s, c) = rot.sin_cos();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let u = dx * c + dy * s;
                let v = -dx * s + dy * c;
                let k = ((u / rx) * (u / rx) + (v / ry) * (v / ry)).sqrt();
                // Approximate signed distance in pixels.
                let d = (k - 1.0) * rx.min(ry);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Ellipse outline (stroked ring) with rotation.
    pub fn ellipse_ring(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, thickness: f32, rgb: [f32; 3], a: f32) {
        if rx <= 0.0 || ry <= 0.0 || thickness <= 0.0 {
            return;
        }
        let ext = rx.max(ry) + thickness + 2.0;
        let x0 = (cx - ext).floor().max(0.0) as usize;
        let x1 = (cx + ext).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - ext).floor().max(0.0) as usize;
        let y1 = (cy + ext).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + ext < 0.0 || cy + ext < 0.0 {
            return;
        }
        let (s, c) = rot.sin_cos();
        let half = thickness * 0.5;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let u = dx * c + dy * s;
                let v = -dx * s + dy * c;
                let k = ((u / rx) * (u / rx) + (v / ry) * (v / ry)).sqrt();
                let d = (k - 1.0) * rx.min(ry);
                let cov = (half - d.abs() + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Tapered burst ray from radius `r0` (widest at `half_width`) to a point at `r1`.
    pub fn ray(&mut self, cx: f32, cy: f32, angle: f32, r0: f32, r1: f32, half_width: f32, rgb: [f32; 3], a: f32) {
        if r1 <= r0 + 0.5 || half_width <= 0.05 {
            return;
        }
        let x0 = (cx - r1 - 1.0).floor().max(0.0) as usize;
        let x1 = (cx + r1 + 1.0).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - r1 - 1.0).floor().max(0.0) as usize;
        let y1 = (cy + r1 + 1.0).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + r1 < 0.0 || cy + r1 < 0.0 {
            return;
        }
        let (s, c) = angle.sin_cos();
        let len = r1 - r0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let along = dx * c + dy * s;
                let perp = (-dx * s + dy * c).abs();
                if along < r0 || along > r1 {
                    continue;
                }
                let t = (along - r0) / len;
                let hw = half_width * (1.0 - t);
                let cov_p = (hw - perp + 0.5).clamp(0.0, 1.0);
                let cov_r = (along - r0 + 0.5).clamp(0.0, 1.0) * (r1 - along + 0.5).clamp(0.0, 1.0);
                let cov = cov_p * cov_r;
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Very soft radial puff (smoke): maximum alpha in the center, smoothly zero at `r`.
    pub fn puff(&mut self, cx: f32, cy: f32, r: f32, rgb: [f32; 3], a: f32) {
        if r <= 0.0 {
            return;
        }
        let x0 = (cx - r - 1.0).floor().max(0.0) as usize;
        let x1 = (cx + r + 1.0).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - r - 1.0).floor().max(0.0) as usize;
        let y1 = (cy + r + 1.0).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + r < 0.0 || cy + r < 0.0 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - cx) / r;
                let dy = (y as f32 + 0.5 - cy) / r;
                let d2 = dx * dx + dy * dy;
                if d2 >= 1.0 {
                    continue;
                }
                let cov = (1.0 - d2).powi(2);
                self.blend(x, y, rgb, a * cov);
            }
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, rgb: [f32; 3], a: f32) {
        let half = thickness * 0.5;
        let ext = r + half + 2.0;
        let x0 = (cx - ext).floor().max(0.0) as usize;
        let x1 = (cx + ext).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - ext).floor().max(0.0) as usize;
        let y1 = (cy + ext).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + ext < 0.0 || cy + ext < 0.0 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = ((dx * dx + dy * dy).sqrt() - r).abs() - half;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Circular arc from angle `a0` to `a1` (radians, screen space: 0 = +x, PI/2 = down).
    /// Sweeps forward from `a0` to `a1` (must be >= `a0`), with round caps.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, a0: f32, a1: f32, rgb: [f32; 3], a: f32) {
        let tau = std::f32::consts::TAU;
        let span = (a1 - a0).min(tau);
        if span <= 1e-4 || r <= 0.0 {
            return;
        }
        let half = thickness * 0.5;
        let ext = r + half + 2.0;
        let x0 = (cx - ext).floor().max(0.0) as usize;
        let x1 = (cx + ext).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (cy - ext).floor().max(0.0) as usize;
        let y1 = (cy + ext).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || cx + ext < 0.0 || cy + ext < 0.0 {
            return;
        }
        let full = span >= tau - 1e-4;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let d = (dist - r).abs() - half;
                let cov_rad = (0.5 - d).clamp(0.0, 1.0);
                if cov_rad <= 0.0 {
                    continue;
                }
                if !full {
                    let ang = dy.atan2(dx);
                    let rel = (ang - a0).rem_euclid(tau);
                    if rel > span {
                        continue;
                    }
                    // Soften the angular ends over ~1.5 px of arc length.
                    let margin = rel.min(span - rel) * r.max(1.0);
                    let cov_ang = (margin / 1.5).clamp(0.0, 1.0);
                    if cov_ang <= 0.0 {
                        continue;
                    }
                    self.blend(x, y, rgb, a * cov_rad * cov_ang);
                } else {
                    self.blend(x, y, rgb, a * cov_rad);
                }
            }
        }
        if !full {
            // Round caps.
            for ang in [a0, a1] {
                self.circle(cx + ang.cos() * r, cy + ang.sin() * r, half, rgb, a);
            }
        }
    }

    /// Round-capped line segment.
    pub fn line(&mut self, ax: f32, ay: f32, bx: f32, by: f32, width: f32, rgb: [f32; 3], a: f32) {
        let half = width * 0.5;
        let ext = half + 2.0;
        let x0 = (ax.min(bx) - ext).floor().max(0.0) as usize;
        let x1 = (ax.max(bx) + ext).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (ay.min(by) - ext).floor().max(0.0) as usize;
        let y1 = (ay.max(by) + ext).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || ax.max(bx) + ext < 0.0 || ay.max(by) + ext < 0.0 {
            return;
        }
        let vx = bx - ax;
        let vy = by - ay;
        let len2 = (vx * vx + vy * vy).max(1e-6);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0);
                let qx = ax + vx * t;
                let qy = ay + vy * t;
                let d = ((px - qx).powi(2) + (py - qy).powi(2)).sqrt() - half;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, rgb, a * cov);
                }
            }
        }
    }

    /// Rounded rectangle fill (SDF).
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, rgb: [f32; 3], a: f32) {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let x0 = (x - 1.0).floor().max(0.0) as usize;
        let x1 = (x + w + 1.0).ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = (y - 1.0).floor().max(0.0) as usize;
        let y1 = (y + h + 1.0).ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if x1 < x0 || y1 < y0 || x + w < 0.0 || y + h < 0.0 {
            return;
        }
        for py in y0..=y1 {
            for px in x0..=x1 {
                let qx = (px as f32 + 0.5 - cx).abs() - (hw - r);
                let qy = (py as f32 + 0.5 - cy).abs() - (hh - r);
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, rgb, a * cov);
                }
            }
        }
    }

    /// Draw a premultiplied canvas over this one (src over dst).
    pub fn draw_canvas(&mut self, src: &Canvas, alpha: f32) {
        if src.w != self.w || src.h != self.h {
            return;
        }
        for (d, s) in self.px.iter_mut().zip(src.px.iter()) {
            let a = s[3] * alpha;
            if a <= 0.0 && s[3] <= 0.0 {
                continue;
            }
            let inv = 1.0 - a;
            d[0] = s[0] * alpha + d[0] * inv;
            d[1] = s[1] * alpha + d[1] * inv;
            d[2] = s[2] * alpha + d[2] * inv;
            d[3] = a + d[3] * inv;
        }
    }

    /// Composite this premultiplied layer over an RGB frame.
    pub fn composite_over(&self, dst: &mut RgbFrame, alpha: f32) {
        for (i, p) in self.px.iter().enumerate() {
            if p[3] <= 0.0 {
                continue;
            }
            let inv = 1.0 - p[3] * alpha;
            let d = &mut dst.data[i * 3..i * 3 + 3];
            d[0] = ((d[0] as f32) * inv + p[0] * alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            d[1] = ((d[1] as f32) * inv + p[1] * alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            d[2] = ((d[2] as f32) * inv + p[2] * alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Bilinear sample of premultiplied values; out-of-bounds is transparent.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        if x < -1.0 || y < -1.0 || x > self.w as f32 || y > self.h as f32 {
            return [0.0; 4];
        }
        let x0 = x.floor() as isize;
        let y0 = y.floor() as isize;
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let mut out = [0.0f32; 4];
        for (oy, wy) in [(0, 1.0 - fy), (1, fy)] {
            for (ox, wx) in [(0, 1.0 - fx), (1, fx)] {
                let sx = x0 + ox;
                let sy = y0 + oy;
                if sx < 0 || sy < 0 || sx >= self.w as isize || sy >= self.h as isize {
                    continue;
                }
                let w = wx * wy;
                let p = self.px[sy as usize * self.w + sx as usize];
                for c in 0..4 {
                    out[c] += p[c] * w;
                }
            }
        }
        out
    }

    /// Draw `src` anchored at `anchor_src` onto this canvas at `anchor_dst`, with scale + rotation.
    pub fn blit_transformed(
        &mut self,
        src: &Canvas,
        anchor_dst: [f32; 2],
        anchor_src: [f32; 2],
        scale: f32,
        rotation: f32,
        alpha: f32,
    ) {
        if scale <= 0.001 || alpha <= 0.001 {
            return;
        }
        // Destination bounds: transformed corners.
        let (s, c) = rotation.sin_cos();
        let corners = [(0.0, 0.0), (src.w as f32, 0.0), (0.0, src.h as f32), (src.w as f32, src.h as f32)];
        let (mut minx, mut maxx, mut miny, mut maxy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for (sx, sy) in corners {
            let dx = (sx - anchor_src[0]) * scale;
            let dy = (sy - anchor_src[1]) * scale;
            let rx = anchor_dst[0] + dx * c - dy * s;
            let ry = anchor_dst[1] + dx * s + dy * c;
            minx = minx.min(rx);
            maxx = maxx.max(rx);
            miny = miny.min(ry);
            maxy = maxy.max(ry);
        }
        let x0 = minx.floor().max(0.0) as usize;
        let x1 = maxx.ceil().min(self.w as f32 - 1.0).max(0.0) as usize;
        let y0 = miny.floor().max(0.0) as usize;
        let y1 = maxy.ceil().min(self.h as f32 - 1.0).max(0.0) as usize;
        if maxx < 0.0 || maxy < 0.0 || x1 < x0 || y1 < y0 {
            return;
        }
        let inv_s = 1.0 / scale;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - anchor_dst[0];
                let dy = y as f32 + 0.5 - anchor_dst[1];
                let ux = (dx * c + dy * s) * inv_s + anchor_src[0];
                let uy = (-dx * s + dy * c) * inv_s + anchor_src[1];
                if ux < -0.5 || uy < -0.5 || ux > src.w as f32 + 0.5 || uy > src.h as f32 + 0.5 {
                    continue;
                }
                let p = src.sample(ux - 0.5, uy - 0.5);
                if p[3] <= 0.0005 {
                    continue;
                }
                let a = (p[3] * alpha).min(1.0);
                let d = &mut self.px[y * self.w + x];
                let inv = 1.0 - a;
                // p is premultiplied by p[3]; rescale to the requested alpha.
                let k = alpha;
                d[0] = p[0] * k + d[0] * inv;
                d[1] = p[1] * k + d[1] * inv;
                d[2] = p[2] * k + d[2] * inv;
                d[3] = a + d[3] * inv;
            }
        }
    }

    /// Convert a premultiplied canvas to straight-alpha RGBA8.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for p in &self.px {
            let a = p[3].clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-5 { (p[0] / a, p[1] / a, p[2] / a) } else { (0.0, 0.0, 0.0) };
            out.extend_from_slice(&[
                (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                (a * 255.0).round() as u8,
            ]);
        }
        out
    }
}

#[inline]
pub fn rgb8(rgb: [u8; 3]) -> [f32; 3] {
    [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0]
}

#[inline]
pub fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Ease-out-back for the log's pop-in.
pub fn ease_out_back(t: f32, overshoot: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = overshoot;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// Simple 2D value noise (deterministic, no external crate).
pub fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 0x00ff_ffff as f32
}

pub fn noise2(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = smoothstep(0.0, 1.0, x - xi as f32);
    let fy = smoothstep(0.0, 1.0, y - yi as f32);
    let a = hash2(xi, yi);
    let b = hash2(xi + 1, yi);
    let c = hash2(xi, yi + 1);
    let d = hash2(xi + 1, yi + 1);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}
