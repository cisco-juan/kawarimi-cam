//! RGB frames, soft person mattes, and bilinear resampling.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbFrame {
    pub width: usize,
    pub height: usize,
    /// Packed RGB8, row-major, `width * height * 3` bytes.
    pub data: Vec<u8>,
}

impl RgbFrame {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![0; width * height * 3] }
    }

    pub fn filled(width: usize, height: usize, rgb: [u8; 3]) -> Self {
        let mut data = vec![0; width * height * 3];
        for px in data.chunks_exact_mut(3) {
            px.copy_from_slice(&rgb);
        }
        Self { width, height, data }
    }

    /// Build from tightly packed RGBA8 bytes, dropping alpha.
    pub fn from_rgba(width: usize, height: usize, rgba: &[u8]) -> Self {
        let mut frame = Self::new(width, height);
        let n = width * height;
        for i in 0..n {
            frame.data[i * 3] = rgba[i * 4];
            frame.data[i * 3 + 1] = rgba[i * 4 + 1];
            frame.data[i * 3 + 2] = rgba[i * 4 + 2];
        }
        frame
    }

    /// Swizzle to BGRA8 for Rune's `ByteFrame` (`Format::Bgra`).
    pub fn write_bgra(&self, out: &mut Vec<u8>) {
        out.clear();
        out.reserve(self.width * self.height * 4);
        for px in self.data.chunks_exact(3) {
            out.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize) -> usize {
        (y * self.width + x) * 3
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 3] {
        let i = self.idx(x, y);
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, rgb: [u8; 3]) {
        let i = self.idx(x, y);
        self.data[i] = rgb[0];
        self.data[i + 1] = rgb[1];
        self.data[i + 2] = rgb[2];
    }

    pub fn flip_horizontal(&self) -> RgbFrame {
        let mut out = RgbFrame::new(self.width, self.height);
        let row = self.width * 3;
        for y in 0..self.height {
            let src = &self.data[y * row..(y + 1) * row];
            let dst = &mut out.data[y * row..(y + 1) * row];
            for x in 0..self.width {
                let s = (self.width - 1 - x) * 3;
                dst[x * 3..x * 3 + 3].copy_from_slice(&src[s..s + 3]);
            }
        }
        out
    }

    /// Bilinear sample in pixel coordinates with edge clamping.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        if self.width == 0 || self.height == 0 {
            return [0.0; 3];
        }
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let p00 = self.get(x0, y0);
        let p10 = self.get(x1, y0);
        let p01 = self.get(x0, y1);
        let p11 = self.get(x1, y1);
        let mut out = [0.0; 3];
        for c in 0..3 {
            let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
            let bot = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
            out[c] = top * (1.0 - fy) + bot * fy;
        }
        out
    }

    /// Bilinear resize to an arbitrary target size.
    pub fn resize(&self, width: usize, height: usize) -> RgbFrame {
        if width == self.width && height == self.height {
            return self.clone();
        }
        let mut out = RgbFrame::new(width, height);
        if self.width == 0 || self.height == 0 || width == 0 || height == 0 {
            return out;
        }
        let sx = self.width as f32 / width as f32;
        let sy = self.height as f32 / height as f32;
        for y in 0..height {
            let fy = ((y as f32 + 0.5) * sy - 0.5).max(0.0);
            for x in 0..width {
                let fx = ((x as f32 + 0.5) * sx - 0.5).max(0.0);
                let p = self.sample(fx, fy);
                let i = (y * width + x) * 3;
                out.data[i] = p[0].round().clamp(0.0, 255.0) as u8;
                out.data[i + 1] = p[1].round().clamp(0.0, 255.0) as u8;
                out.data[i + 2] = p[2].round().clamp(0.0, 255.0) as u8;
            }
        }
        out
    }

    /// Downsample by an integer factor then box-blur; used for background fallback fill.
    pub fn box_blur(&self, radius: usize) -> RgbFrame {
        if radius == 0 {
            return self.clone();
        }
        let (w, h) = (self.width, self.height);
        let mut tmp = vec![0u32; w * h * 3];
        // Separable box blur with running sums over a clamped window.
        let mut horiz = vec![0u8; w * h * 3];
        let win = (radius * 2 + 1) as u32;
        for y in 0..h {
            let mut sums = [0u32; 3];
            for dx in -(radius as isize)..=(radius as isize) {
                let x = dx.clamp(0, w as isize - 1) as usize;
                let p = self.get(x, y);
                for c in 0..3 {
                    sums[c] += p[c] as u32;
                }
            }
            for x in 0..w {
                let i = (y * w + x) * 3;
                for c in 0..3 {
                    horiz[i + c] = (sums[c] / win) as u8;
                }
                let out_x = (x as isize - radius as isize).clamp(0, w as isize - 1) as usize;
                let in_x = (x as isize + radius as isize + 1).clamp(0, w as isize - 1) as usize;
                let po = self.get(out_x, y);
                let pi = self.get(in_x, y);
                for c in 0..3 {
                    sums[c] = sums[c] - po[c] as u32 + pi[c] as u32;
                }
            }
        }
        for x in 0..w {
            let mut sums = [0u32; 3];
            for dy in -(radius as isize)..=(radius as isize) {
                let y = dy.clamp(0, h as isize - 1) as usize;
                let i = (y * w + x) * 3;
                for c in 0..3 {
                    sums[c] += horiz[i + c] as u32;
                }
            }
            for y in 0..h {
                let i = (y * w + x) * 3;
                for c in 0..3 {
                    tmp[i + c] = sums[c] / win;
                }
                let out_y = (y as isize - radius as isize).clamp(0, h as isize - 1) as usize;
                let in_y = (y as isize + radius as isize + 1).clamp(0, h as isize - 1) as usize;
                let io = (out_y * w + x) * 3;
                let ii = (in_y * w + x) * 3;
                for c in 0..3 {
                    sums[c] = sums[c] - horiz[io + c] as u32 + horiz[ii + c] as u32;
                }
            }
        }
        let mut out = RgbFrame::new(w, h);
        for i in 0..w * h * 3 {
            out.data[i] = tmp[i] as u8;
        }
        out
    }
}

/// Soft person matte: 1.0 = person, 0.0 = background.
#[derive(Clone, Debug)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct BBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl BBox {
    pub fn width(&self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }
    pub fn height(&self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }
    pub fn center(&self) -> [f32; 2] {
        [(self.x0 + self.x1) * 0.5, (self.y0 + self.y1) * 0.5]
    }
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![0.0; width * height] }
    }

    pub fn filled(width: usize, height: usize, value: f32) -> Self {
        Self { width, height, data: vec![value; width * height] }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, v: f32) {
        self.data[y * self.width + x] = v.clamp(0.0, 1.0);
    }

    /// Fraction of pixels above `threshold`.
    pub fn coverage(&self, threshold: f32) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        let n = self.data.iter().filter(|&&v| v > threshold).count();
        n as f32 / self.data.len() as f32
    }

    /// Bounding box of pixels above `threshold`, in pixels.
    pub fn bbox(&self, threshold: f32) -> Option<BBox> {
        let (mut x0, mut y0) = (usize::MAX, usize::MAX);
        let (mut x1, mut y1) = (0usize, 0usize);
        let mut any = false;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.data[y * self.width + x] > threshold {
                    any = true;
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if !any {
            None
        } else {
            Some(BBox { x0: x0 as f32, y0: y0 as f32, x1: (x1 + 1) as f32, y1: (y1 + 1) as f32 })
        }
    }

    /// Bilinear resize (pixel-center aligned).
    pub fn resize(&self, width: usize, height: usize) -> Mask {
        if width == self.width && height == self.height {
            return self.clone();
        }
        let mut out = Mask::new(width, height);
        if self.width == 0 || self.height == 0 || width == 0 || height == 0 {
            return out;
        }
        let sx = self.width as f32 / width as f32;
        let sy = self.height as f32 / height as f32;
        for y in 0..height {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (self.height - 1) as f32);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(self.height - 1);
            let wy = fy - y0 as f32;
            for x in 0..width {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (self.width - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(self.width - 1);
                let wx = fx - x0 as f32;
                let top = self.get(x0, y0) * (1.0 - wx) + self.get(x1, y0) * wx;
                let bot = self.get(x0, y1) * (1.0 - wx) + self.get(x1, y1) * wx;
                out.data[y * width + x] = (top * (1.0 - wy) + bot * wy).clamp(0.0, 1.0);
            }
        }
        out
    }

    /// Separable box blur (clamped edges), useful to dilate/feather a matte.
    pub fn box_blur(&self, radius: usize) -> Mask {
        if radius == 0 {
            return self.clone();
        }
        let (w, h) = (self.width, self.height);
        let mut horiz = vec![0.0f32; w * h];
        let mut out = Mask::new(w, h);
        let inv = 1.0 / (radius * 2 + 1) as f32;
        for y in 0..h {
            let mut sum = 0.0f32;
            for dx in -(radius as isize)..=(radius as isize) {
                let x = dx.clamp(0, w as isize - 1) as usize;
                sum += self.data[y * w + x];
            }
            for x in 0..w {
                horiz[y * w + x] = sum * inv;
                let ox = (x as isize - radius as isize).clamp(0, w as isize - 1) as usize;
                let ix = (x as isize + radius as isize + 1).clamp(0, w as isize - 1) as usize;
                sum += self.data[y * w + ix] - self.data[y * w + ox];
            }
        }
        for x in 0..w {
            let mut sum = 0.0f32;
            for dy in -(radius as isize)..=(radius as isize) {
                let y = dy.clamp(0, h as isize - 1) as usize;
                sum += horiz[y * w + x];
            }
            for y in 0..h {
                out.data[y * w + x] = (sum * inv).clamp(0.0, 1.0);
                let oy = (y as isize - radius as isize).clamp(0, h as isize - 1) as usize;
                let iy = (y as isize + radius as isize + 1).clamp(0, h as isize - 1) as usize;
                sum += horiz[iy * w + x] - horiz[oy * w + x];
            }
        }
        out
    }

    /// Conservative person region for background modelling: blur the matte and remap so small
    /// interior holes (dark clothing, low-confidence patches) close and the silhouette grows by
    /// roughly `radius` pixels. Values stay soft (1 = definitely person, 0 = background).
    pub fn conservative(&self, radius: usize) -> Mask {
        let blurred = self.box_blur(radius.max(1));
        let mut out = Mask::new(self.width, self.height);
        for (o, &b) in out.data.iter_mut().zip(blurred.data.iter()) {
            *o = smoothstep(0.03, 0.22, b);
        }
        out
    }

    /// Matte used to hide a person behind the background plate. A short pre-blur removes
    /// isolated matte specks/wisps (hair noise), then the cleaned silhouette is grown by roughly
    /// `radius * 0.6` pixels with a soft feather so hair and shoulders fade out cleanly.
    pub fn cover_matte(&self, radius: usize) -> Mask {
        let radius = radius.max(2);
        let pre = self.box_blur((radius / 2).max(1));
        let mut cleaned = Mask::new(self.width, self.height);
        for (o, &b) in cleaned.data.iter_mut().zip(pre.data.iter()) {
            *o = smoothstep(0.12, 0.48, b);
        }
        let grown = cleaned.box_blur(radius);
        let mut out = Mask::new(self.width, self.height);
        for i in 0..out.data.len() {
            out.data[i] = smoothstep(0.06, 0.44, grown.data[i]).max(cleaned.data[i]);
        }
        out
    }

    /// Expand and feather a soft matte: blur then remap so the rim is pushed outward a few
    /// pixels (hiding hair/edge halo) and the transition stays soft.
    pub fn dilate_feather(&self, radius: usize) -> Mask {
        let blurred = self.box_blur(radius);
        let mut out = Mask::new(self.width, self.height);
        for (o, &b) in out.data.iter_mut().zip(blurred.data.iter()) {
            *o = smoothstep(0.06, 0.38, b);
        }
        out
    }
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_matte_removes_specks_and_grows_the_silhouette() {
        let mut m = Mask::new(80, 60);
        for y in 20..50 {
            for x in 25..45 {
                m.set(x, y, 1.0);
            }
        }
        // Isolated noisy specks (hair wisps far from the body) and an interior hole.
        for (x, y) in [(56usize, 28usize), (59, 30), (12, 44), (9, 47), (24, 33), (26, 34)] {
            m.set(x, y, 0.5);
        }
        m.set(35, 35, 0.0);
        let cover = m.cover_matte(5);
        // Specks disappear.
        assert!(cover.get(56, 28) < 0.05, "speck leaked: {}", cover.get(56, 28));
        assert!(cover.get(59, 30) < 0.05);
        assert!(cover.get(12, 44) < 0.05);
        // The interior hole is closed.
        assert!(cover.get(35, 35) > 0.95, "interior hole not filled: {}", cover.get(35, 35));
        // The silhouette grows outward (pixel just outside the old edge) and stays transparent far away.
        assert!(cover.get(23, 35) > 0.15, "edge did not grow: {}", cover.get(23, 35));
        assert!(cover.get(45, 35) > 0.15, "right edge did not grow: {}", cover.get(45, 35));
        assert!(cover.get(4, 4) < 0.01);
    }
}
