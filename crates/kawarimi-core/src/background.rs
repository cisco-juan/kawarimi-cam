//! Clean background plate capture.
//!
//! The substitution effect needs the room *without* the person. The model watches every frame:
//!
//! * if the scene looks empty it locks the frame as a clean plate automatically;
//! * while a person is in view it keeps collecting background pixels outside the person matte;
//! * the user can request a recapture: a short countdown asks them to step out of frame, the
//!   first empty frame is locked clean, and if the countdown expires anyway the collected
//!   background pixels are completed with an inpainting fill so the effect still works.

use crate::frame::{Mask, RgbFrame};

/// Person coverage below which the scene counts as empty.
pub const EMPTY_COVERAGE: f32 = 0.17;
/// Matte values below this are treated as background when collecting pixels.
pub const BG_PIXEL_THRESHOLD: f32 = 0.25;
/// Consecutive empty frames needed to auto-lock a clean plate.
pub const AUTO_LOCK_FRAMES: u32 = 3;
/// Manual recapture countdown, in seconds.
pub const MANUAL_COUNTDOWN: f32 = 3.0;

/// Radius (pixels) by which the person matte is grown before deciding what is background.
pub fn person_margin(height: usize) -> usize {
    ((height / 34).max(10)).min(20)
}

#[derive(Clone, Debug)]
pub struct BackgroundPlate {
    pub width: usize,
    pub height: usize,
    /// Complete RGB background (observed pixels plus inpainted unseen ones).
    pub rgb: Vec<u8>,
    /// Fraction of pixels that were genuinely observed as background.
    pub coverage: f32,
    /// True when the plate came from an empty scene (or nearly full observation).
    pub clean: bool,
}

impl BackgroundPlate {
    /// A clean plate from a full background frame.
    pub fn from_clean(frame: &RgbFrame) -> Self {
        Self { width: frame.width, height: frame.height, rgb: frame.data.clone(), coverage: 1.0, clean: true }
    }

    pub fn frame(&self) -> RgbFrame {
        RgbFrame { width: self.width, height: self.height, data: self.rgb.clone() }
    }
}

#[derive(Clone, Debug)]
struct Accumulator {
    rgb: Vec<u8>,
    filled: Vec<bool>,
    filled_count: usize,
}

impl Accumulator {
    fn new(w: usize, h: usize) -> Self {
        Self { rgb: vec![0; w * h * 3], filled: vec![false; w * h], filled_count: 0 }
    }

    fn clear(&mut self) {
        self.filled.fill(false);
        self.filled_count = 0;
    }

    fn observe(&mut self, frame: &RgbFrame, region: &Mask) {
        let n = (frame.width * frame.height).min(region.data.len());
        for i in 0..n {
            if region.data[i] < BG_PIXEL_THRESHOLD {
                self.rgb[i * 3..i * 3 + 3].copy_from_slice(&frame.data[i * 3..i * 3 + 3]);
                if !self.filled[i] {
                    self.filled[i] = true;
                    self.filled_count += 1;
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct BackgroundModel {
    pub width: usize,
    pub height: usize,
    acc: Accumulator,
    plate: Option<BackgroundPlate>,
    /// Seconds left in a manual recapture countdown, if one is running.
    pub countdown: Option<f32>,
    empty_streak: u32,
    /// Latest frame seen (used as the inpainting source when a plate is completed partially).
    last_frame: Option<RgbFrame>,
    /// Person coverage of the latest frame.
    pub last_coverage: f32,
    /// Increments every time a plate gets locked (lets the UI notice fresh captures).
    pub lock_serial: u64,
}

impl BackgroundModel {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            acc: Accumulator::new(width, height),
            plate: None,
            countdown: None,
            empty_streak: 0,
            last_frame: None,
            last_coverage: 0.0,
            lock_serial: 0,
        }
    }

    pub fn plate(&self) -> Option<&BackgroundPlate> {
        self.plate.as_ref()
    }

    pub fn is_locked(&self) -> bool {
        self.plate.is_some()
    }

    /// Fraction of the frame already collected as background while no plate is locked yet
    /// (0.0 once locked; see `plate().coverage` for the locked plate).
    pub fn collected_coverage(&self) -> f32 {
        self.acc.filled_count as f32 / (self.width * self.height).max(1) as f32
    }

    /// Start a manual recapture: clears the current plate and runs the countdown.
    pub fn begin_recapture(&mut self) {
        self.plate = None;
        self.acc.clear();
        self.empty_streak = 0;
        self.countdown = Some(MANUAL_COUNTDOWN);
    }

    /// Cancel the countdown (e.g. on a demo reset) without locking.
    pub fn cancel(&mut self) {
        self.countdown = None;
    }

    /// Feed one live frame with its person matte. `dt` is the time since the previous frame.
    pub fn observe(&mut self, frame: &RgbFrame, mask: &Mask, dt: f32) {
        if frame.width != self.width || frame.height != self.height {
            self.width = frame.width;
            self.height = frame.height;
            self.acc = Accumulator::new(frame.width, frame.height);
            self.plate = None;
        }
        self.last_frame = Some(frame.clone());
        if self.plate.is_some() {
            return;
        }
        // Grow the matte a little and close holes so person pixels never leak into the plate.
        let region = mask.conservative(person_margin(self.height));
        let coverage = region.coverage(0.45);
        self.last_coverage = coverage;
        let empty = coverage < EMPTY_COVERAGE;

        if let Some(t) = self.countdown.as_mut() {
            *t -= dt.max(0.0);
        }

        if empty {
            self.empty_streak = self.empty_streak.saturating_add(1);
        } else {
            self.empty_streak = 0;
        }

        // A genuinely empty scene locks immediately (during a countdown) or after a short
        // confirmation streak (auto capture).
        let countdown_running = self.countdown.is_some();
        if empty && (countdown_running || self.empty_streak >= AUTO_LOCK_FRAMES) {
            self.lock_clean(frame);
            return;
        }

        self.acc.observe(frame, &region);
        if let Some(t) = self.countdown {
            if t <= 0.0 {
                self.lock_partial();
            }
        }
    }

    fn lock_clean(&mut self, frame: &RgbFrame) {
        self.plate = Some(BackgroundPlate::from_clean(frame));
        self.countdown = None;
        self.empty_streak = 0;
        self.lock_serial += 1;
    }

    fn lock_partial(&mut self) {
        let plate = self.plate_from_history();
        self.plate = Some(plate);
        self.countdown = None;
        self.empty_streak = 0;
        self.lock_serial += 1;
    }

    /// Complete a plate from everything collected so far (plus the latest frame's background
    /// pixels when `frame`/`mask` are given). Used when the countdown expires and as the
    /// trigger-time fallback when no clean plate has been locked yet.
    pub fn plate_from_history_with(&self, frame: Option<(&RgbFrame, &Mask)>) -> BackgroundPlate {
        let w = self.width;
        let h = self.height;
        let total = w * h;
        let mut filled = self.acc.filled.clone();
        let mut rgb = self.acc.rgb.clone();
        // Merge any new background pixels from the current frame.
        if let (Some((frame, mask)), Some(last)) = (frame, &self.last_frame) {
            let _ = last;
            if frame.width == w && frame.height == h {
                let region = mask.conservative(person_margin(h));
                for i in 0..total {
                    if region.data.get(i).copied().unwrap_or(1.0) < BG_PIXEL_THRESHOLD {
                        rgb[i * 3..i * 3 + 3].copy_from_slice(&frame.data[i * 3..i * 3 + 3]);
                        filled[i] = true;
                    }
                }
            }
        }
        let known = filled.iter().filter(|&&f| f).count();
        let coverage = known as f32 / total.max(1) as f32;
        if known == 0 {
            let rgb = self.last_frame.as_ref().map(|f| f.data.clone()).unwrap_or_else(|| vec![24; total * 3]);
            return BackgroundPlate { width: w, height: h, rgb, coverage: 0.0, clean: false };
        }
        // Inpaint source: latest frame colours at filled pixels, history colours elsewhere.
        let mut source = self.last_frame.as_ref().map(|f| f.data.clone()).unwrap_or_else(|| vec![0; total * 3]);
        for i in 0..total {
            if filled[i] {
                source[i * 3..i * 3 + 3].copy_from_slice(&rgb[i * 3..i * 3 + 3]);
            }
        }
        let src_frame = RgbFrame { width: w, height: h, data: source };
        let inpainted = inpaint_background(&src_frame, &filled);
        // Known pixels keep their collected colour exactly; only unknown pixels are inpainted.
        let mut plate_rgb = vec![0u8; total * 3];
        for i in 0..total {
            if filled[i] {
                plate_rgb[i * 3..i * 3 + 3].copy_from_slice(&rgb[i * 3..i * 3 + 3]);
            } else {
                plate_rgb[i * 3..i * 3 + 3].copy_from_slice(&inpainted[i * 3..i * 3 + 3]);
            }
        }
        BackgroundPlate { width: w, height: h, rgb: plate_rgb, coverage, clean: coverage > 0.92 }
    }

    /// Complete a plate from the collected history alone (latest frame used for inpainting).
    pub fn plate_from_history(&self) -> BackgroundPlate {
        self.plate_from_history_with(None)
    }
}

/// Solve a small dense linear system `A x = b` (k x k, three right-hand sides) by Gaussian
/// elimination with partial pivoting.
fn solve3(mut a: Vec<Vec<f64>>, mut b: Vec<[f64; 3]>) -> Option<Vec<[f64; 3]>> {
    let k = a.len();
    for col in 0..k {
        let mut piv = col;
        let mut best = a[col][col].abs();
        for row in col + 1..k {
            let v = a[row][col].abs();
            if v > best {
                best = v;
                piv = row;
            }
        }
        if best < 1e-10 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        let d = a[col][col];
        for j in col..k {
            a[col][j] /= d;
        }
        for c in 0..3 {
            b[col][c] /= d;
        }
        for row in 0..k {
            if row == col {
                continue;
            }
            let f = a[row][col];
            if f == 0.0 {
                continue;
            }
            for j in col..k {
                a[row][j] -= f * a[col][j];
            }
            for c in 0..3 {
                b[row][c] -= f * b[col][c];
            }
        }
    }
    Some(b)
}

const SURFACE_K: usize = 10;

fn surface_features(u: f64, v: f64) -> [f64; SURFACE_K] {
    let u2 = u * u;
    let v2 = v * v;
    [1.0, u, v, u2, u * v, v2, u2 * u, u2 * v, u * v2, v2 * v]
}

/// Fit a smooth cubic colour surface (per channel, shared robust weights) to the known
/// background pixels. Returns (`[channel][feature]` coefficients, confidence): confidence is
/// high when the known area is dominated by a smooth backdrop (walls, ceilings) so the fit can
/// safely fill holes.
fn fit_background_surface(frame: &RgbFrame, filled: &[bool]) -> Option<([[f64; SURFACE_K]; 3], f32)> {
    let w = frame.width;
    let h = frame.height;
    // Sample interior known pixels (all four direct neighbours known) to avoid boundary halos.
    let mut sx: Vec<usize> = Vec::with_capacity(8192);
    let mut sy: Vec<usize> = Vec::with_capacity(8192);
    let mut sc: Vec<[f64; 3]> = Vec::with_capacity(8192);
    let step = 3usize.max(1);
    let mut y = 1;
    while y + 1 < h {
        let mut x = 1;
        while x + 1 < w {
            let i = y * w + x;
            if filled[i] && filled[i - 1] && filled[i + 1] && filled[i - w] && filled[i + w] {
                let p = frame.get(x, y);
                sx.push(x);
                sy.push(y);
                sc.push([p[0] as f64, p[1] as f64, p[2] as f64]);
            }
            x += step;
        }
        y += step;
    }
    let n = sx.len();
    if n < 120 {
        return None;
    }
    let cw = w as f64 * 0.5;
    let chh = h as f64 * 0.5;
    let feat = |x: usize, y: usize| -> [f64; SURFACE_K] {
        let u = (x as f64 + 0.5 - cw) / cw;
        let v = (y as f64 + 0.5 - chh) / chh;
        surface_features(u, v)
    };
    let mut weights = vec![1.0f64; n];
    let mut coeff: Vec<[f64; 3]> = vec![[0.0f64; 3]; SURFACE_K];
    let mut scale = 8.0f64;
    let mut inliers = 1.0f64;
    for _ in 0..6 {
        let mut a = vec![vec![0.0f64; SURFACE_K]; SURFACE_K];
        let mut b = vec![[0.0f64; 3]; SURFACE_K];
        for s in 0..n {
            let wt = weights[s];
            if wt <= 1e-6 {
                continue;
            }
            let f = feat(sx[s], sy[s]);
            for r in 0..SURFACE_K {
                for c in 0..SURFACE_K {
                    a[r][c] += wt * f[r] * f[c];
                }
                for ch in 0..3 {
                    b[r][ch] += wt * f[r] * sc[s][ch];
                }
            }
        }
        // Tiny ridge for numerical stability of the cubic terms.
        for k in 0..SURFACE_K {
            a[k][k] += 1e-6;
        }
        coeff = solve3(a, b)?;
        let mut res = vec![0.0f64; n];
        for s in 0..n {
            let f = feat(sx[s], sy[s]);
            let mut e = 0.0;
            for ch in 0..3 {
                let mut pred = 0.0;
                for k in 0..SURFACE_K {
                    pred += coeff[k][ch] * f[k];
                }
                e += (pred - sc[s][ch]).abs();
            }
            res[s] = e / 3.0;
        }
        let mut sorted = res.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = sorted[n / 2];
        scale = (1.4826 * med).max(0.5);
        let c = 4.685 * scale;
        let mut inl = 0usize;
        for s in 0..n {
            let t = res[s] / c;
            weights[s] = if t < 1.0 { (1.0 - t * t).powi(2) } else { 0.0 };
            if res[s] < 2.5 * scale {
                inl += 1;
            }
        }
        inliers = inl as f64 / n as f64;
    }
    let smooth = 1.0 - smoothstep_f(7.0, 22.0, scale as f32);
    let cover = smoothstep_f(0.40, 0.75, inliers as f32);
    let confidence = smooth * cover;
    let mut by_ch = [[0.0f64; SURFACE_K]; 3];
    for k in 0..SURFACE_K {
        for ch in 0..3 {
            by_ch[ch][k] = coeff[k][ch];
        }
    }
    Some((by_ch, confidence as f32))
}

fn smoothstep_f(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Reconstruct unseen background pixels from the observed ones with a multi-scale "push-pull"
/// fill plus matched sensor grain:
///
/// 1. **Pull (pyramid)** — known background pixels are averaged into coarser and coarser grids.
///    Unknown regions then pull their colour back down from those coarse averages, so the wall's
///    real colours and lighting gradient continue inward smoothly (no directional streaks from
///    dark objects at the boundary, no flat gray blob).
/// 2. **Refine** — a few Jacobi passes at full resolution blend the fine seams while keeping
///    known pixels fixed.
/// 3. **Sensor grain** — noise matched to the measured grain of the known background avoids a
///    suspiciously plastic patch.
fn inpaint_background(frame: &RgbFrame, filled: &[bool]) -> Vec<u8> {
    let w = frame.width.max(1);
    let h = frame.height.max(1);
    let n = w * h;
    let known_count = (0..n).filter(|&i| filled.get(i).copied().unwrap_or(false)).count();
    if known_count == n {
        return frame.data.clone();
    }
    if known_count == 0 {
        return vec![24, 27, 34].iter().copied().cycle().take(n * 3).collect();
    }

    // --- Build the push-pull pyramid ---------------------------------------------------------
    struct Level {
        w: usize,
        h: usize,
        /// Premultiplied colour sum (colour * weight).
        cw: Vec<[f32; 3]>,
        /// Known weight per pixel (1 = fully known, 0 = unknown).
        wt: Vec<f32>,
    }
    let mut levels: Vec<Level> = Vec::new();
    let mut l0_cw = vec![[0.0f32; 3]; n];
    let mut l0_wt = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if filled.get(i).copied().unwrap_or(false) {
                let p = frame.get(x, y);
                l0_cw[i] = [p[0] as f32, p[1] as f32, p[2] as f32];
                l0_wt[i] = 1.0;
            }
        }
    }
    levels.push(Level { w, h, cw: l0_cw, wt: l0_wt });
    loop {
        let last = levels.last().unwrap();
        if last.w <= 4 && last.h <= 4 {
            break;
        }
        let nw = (last.w + 1) / 2;
        let nh = (last.h + 1) / 2;
        let mut cw = vec![[0.0f32; 3]; nw * nh];
        let mut wt = vec![0.0f32; nw * nh];
        for cy in 0..nh {
            for cx in 0..nw {
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0f32;
                let mut count = 0.0f32;
                for dy in 0..2 {
                    let y = cy * 2 + dy;
                    if y >= last.h {
                        continue;
                    }
                    for dx in 0..2 {
                        let x = cx * 2 + dx;
                        if x >= last.w {
                            continue;
                        }
                        let i = y * last.w + x;
                        let wv = last.wt[i];
                        for c in 0..3 {
                            acc[c] += last.cw[i][c];
                        }
                        wsum += wv;
                        count += 1.0;
                    }
                }
                let _ = wsum;
                let j = cy * nw + cx;
                cw[j] = [acc[0] / count, acc[1] / count, acc[2] / count];
                wt[j] = (wsum / count).clamp(0.0, 1.0);
            }
        }
        levels.push(Level { w: nw, h: nh, cw, wt });
    }

    // --- Coarsest level: normalise, diffusing colour into empty cells ------------------------
    let coarsest = levels.len() - 1;
    let cw_dim = (levels[coarsest].w, levels[coarsest].h);
    let cn = cw_dim.0 * cw_dim.1;
    let mut col = vec![[0.0f32; 3]; cn];
    let mut known = vec![false; cn];
    for i in 0..cn {
        let wv = levels[coarsest].wt[i];
        if wv > 1e-4 {
            col[i] = [levels[coarsest].cw[i][0] / wv, levels[coarsest].cw[i][1] / wv, levels[coarsest].cw[i][2] / wv];
            known[i] = true;
        }
    }
    if !known.iter().any(|&k| k) {
        col.fill([128.0, 132.0, 138.0]);
        known.fill(true);
    }
    for _ in 0..(cw_dim.0 + cw_dim.1) {
        let mut next = col.clone();
        let mut next_known = known.clone();
        let mut changed = false;
        for y in 0..cw_dim.1 {
            for x in 0..cw_dim.0 {
                let i = y * cw_dim.0 + x;
                if known[i] {
                    continue;
                }
                let mut acc = [0.0f32; 3];
                let mut cnt = 0.0f32;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= cw_dim.0 as i32 || ny >= cw_dim.1 as i32 {
                        continue;
                    }
                    let ni = ny as usize * cw_dim.0 + nx as usize;
                    if known[ni] {
                        for c in 0..3 {
                            acc[c] += col[ni][c];
                        }
                        cnt += 1.0;
                    }
                }
                if cnt > 0.0 {
                    next[i] = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                    next_known[i] = true;
                    changed = true;
                }
            }
        }
        col = next;
        known = next_known;
        if !changed {
            break;
        }
    }

    // --- Pull back down: blend local premultiplied colour with the upsampled coarse fill ----
    let mut up = col; // coarse normalised colour
    let mut up_w = cw_dim.0;
    let mut up_h = cw_dim.1;
    for lvl in (0..coarsest).rev() {
        let lv = &levels[lvl];
        let (lw, lh) = (lv.w, lv.h);
        let mut out = vec![[0.0f32; 3]; lw * lh];
        let sx = up_w as f32 / lw as f32;
        let sy = up_h as f32 / lh as f32;
        for y in 0..lh {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, up_h as f32 - 1.0);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(up_h - 1);
            let wy = fy - y0 as f32;
            for x in 0..lw {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, up_w as f32 - 1.0);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(up_w - 1);
                let wx = fx - x0 as f32;
                let i = y * lw + x;
                let wv = lv.wt[i].clamp(0.0, 1.0);
                if wv >= 0.999 {
                    out[i] = lv.cw[i];
                    continue;
                }
                let mut coarse = [0.0f32; 3];
                for c in 0..3 {
                    let top = up[y0 * up_w + x0][c] * (1.0 - wx) + up[y0 * up_w + x1][c] * wx;
                    let bot = up[y1 * up_w + x0][c] * (1.0 - wx) + up[y1 * up_w + x1][c] * wx;
                    coarse[c] = top * (1.0 - wy) + bot * wy;
                }
                if wv <= 1e-4 {
                    out[i] = coarse;
                } else {
                    // Local premultiplied colour normalised by its weight, blended with coarse.
                    let inv = 1.0 / wv;
                    for c in 0..3 {
                        out[i][c] = lv.cw[i][c] * inv * wv + coarse[c] * (1.0 - wv);
                    }
                }
            }
        }
        up = out;
        up_w = lw;
        up_h = lh;
    }

    // --- Full-resolution Jacobi refinement on unknown pixels ----------------------------------
    let mut cur = up;
    let mut next = cur.clone();
    for _ in 0..12 {
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let i = row + x;
                if filled[i] {
                    next[i] = cur[i];
                    continue;
                }
                let l = cur[if x > 0 { i - 1 } else { i }];
                let r = cur[if x + 1 < w { i + 1 } else { i }];
                let u = cur[if y > 0 { i - w } else { i }];
                let d = cur[if y + 1 < h { i + w } else { i }];
                next[i] = [(l[0] + r[0] + u[0] + d[0]) * 0.25, (l[1] + r[1] + u[1] + d[1]) * 0.25, (l[2] + r[2] + u[2] + d[2]) * 0.25];
            }
        }
        std::mem::swap(&mut cur, &mut next);
    }

    // --- Estimate sensor grain from the known region -----------------------------------------
    let mut diff_sum = 0.0f64;
    let mut diff_n = 0u64;
    let step = 3usize.max(1);
    let mut y = 1;
    while y + 1 < h {
        let mut x = 1;
        while x + 1 < w {
            let i = y * w + x;
            if filled[i] && filled[i + 1] {
                let a = frame.get(x, y);
                let b = frame.get(x + 1, y);
                let la = (a[0] as f32 + a[1] as f32 + a[2] as f32) / 3.0;
                let lb = (b[0] as f32 + b[1] as f32 + b[2] as f32) / 3.0;
                diff_sum += (la - lb).abs() as f64;
                diff_n += 1;
            }
            x += step;
        }
        y += step;
    }
    let sigma = if diff_n > 0 { ((diff_sum / diff_n as f64) as f32 / 1.128).clamp(0.7, 5.0) } else { 1.5 };

    // --- Robust smooth background surface (walls) for the hole -------------------------------
    // Fit a smooth colour surface to the known background; then anchor it to the real boundary
    // colours with a diffused correction field (Poisson-style blending). The hole interior takes
    // the clean wall gradient of the model, while the seam stays continuous with real pixels.
    if let Some((by_ch, confidence)) = fit_background_surface(frame, filled) {
        if confidence > 0.04 {
            let cw = w as f64 * 0.5;
            let chh = h as f64 * 0.5;
            let model_at = |x: usize, y: usize| -> [f32; 3] {
                let f = surface_features((x as f64 + 0.5 - cw) / cw, (y as f64 + 0.5 - chh) / chh);
                let mut out = [0.0f32; 3];
                for c in 0..3 {
                    let mut v = 0.0;
                    for k in 0..SURFACE_K {
                        v += by_ch[c][k] * f[k];
                    }
                    out[c] = v as f32;
                }
                out
            };
            // Correction at hole pixels adjacent to known pixels: real boundary colour - model.
            let mut delta = vec![[0.0f32; 3]; n];
            let mut fixed = vec![false; n];
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if filled[i] {
                        continue;
                    }
                    let mut sum = [0.0f32; 3];
                    let mut cnt = 0.0f32;
                    let mut visit = |ni: usize| {
                        if filled[ni] {
                            let p = frame.get(ni % w, ni / w);
                            sum[0] += p[0] as f32;
                            sum[1] += p[1] as f32;
                            sum[2] += p[2] as f32;
                            cnt += 1.0;
                        }
                    };
                    if x > 0 {
                        visit(i - 1);
                    }
                    if x + 1 < w {
                        visit(i + 1);
                    }
                    if y > 0 {
                        visit(i - w);
                    }
                    if y + 1 < h {
                        visit(i + w);
                    }
                    if cnt > 0.0 {
                        let m = model_at(x, y);
                        for c in 0..3 {
                            delta[i][c] = (sum[c] / cnt - m[c]).clamp(-90.0, 90.0);
                        }
                        fixed[i] = true;
                    }
                }
            }
            // Diffuse the correction inward (harmonic extension).
            for _ in 0..48 {
                for y in 0..h {
                    let row = y * w;
                    for x in 0..w {
                        let i = row + x;
                        if filled[i] || fixed[i] {
                            continue;
                        }
                        let mut acc = [0.0f32; 3];
                        let mut cnt = 0.0f32;
                        let mut visit = |ni: usize| {
                            if filled[ni] {
                                return;
                            }
                            for c in 0..3 {
                                acc[c] += delta[ni][c];
                            }
                            cnt += 1.0;
                        };
                        if x > 0 {
                            visit(i - 1);
                        }
                        if x + 1 < w {
                            visit(i + 1);
                        }
                        if y > 0 {
                            visit(i - w);
                        }
                        if y + 1 < h {
                            visit(i + w);
                        }
                        if cnt > 0.0 {
                            for c in 0..3 {
                                delta[i][c] = acc[c] / cnt;
                            }
                        }
                    }
                }
            }
            // Blend model + correction into the push-pull fill (full weight away from the rim).
            let conf = confidence.clamp(0.0, 1.0);
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if filled[i] {
                        continue;
                    }
                    let m = model_at(x, y);
                    for c in 0..3 {
                        let planned = (m[c] + delta[i][c]).clamp(0.0, 255.0);
                        cur[i][c] = cur[i][c] + (planned - cur[i][c]) * conf;
                    }
                }
            }
        }
    }

    // --- Compose with matched grain -----------------------------------------------------------
    let mut out = vec![0u8; n * 3];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let o = i * 3;
            if filled[i] {
                out[o..o + 3].copy_from_slice(&frame.data[o..o + 3]);
            } else {
                for c in 0..3 {
                    let k = c as i32 * 37;
                    let noise = (crate::draw::hash2(x as i32 * 3 + 11 + k, y as i32 * 5 + 7 + k) - 0.5) * 2.0 * sigma * 1.15;
                    out[o + c] = (cur[i][c] + noise).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    out
}

/// Build a complete plate from observed background pixels; unseen pixels are reconstructed by
/// inpainting from the surrounding room (used when no clean frame was captured).
pub fn complete_plate(frame: &RgbFrame, mask: &Mask) -> BackgroundPlate {
    let w = frame.width;
    let h = frame.height;
    let total = w * h;
    let region = mask.conservative(person_margin(h));
    let mut filled = vec![false; total];
    let mut count = 0usize;
    for i in 0..total {
        if region.data.get(i).copied().unwrap_or(0.0) < BG_PIXEL_THRESHOLD {
            filled[i] = true;
            count += 1;
        }
    }
    let rgb = inpaint_background(frame, &filled);
    let coverage = count as f32 / total.max(1) as f32;
    BackgroundPlate { width: w, height: h, rgb, coverage, clean: coverage > 0.92 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_with(person: bool, w: usize, h: usize) -> (RgbFrame, Mask) {
        let mut frame = RgbFrame::filled(w, h, [40, 90, 160]);
        let mut mask = Mask::new(w, h);
        if person {
            // A 30% wide vertical stripe in the middle.
            for y in 0..h {
                for x in w * 3 / 10..w * 6 / 10 {
                    frame.set(x, y, [200, 60, 40]);
                    mask.set(x, y, 1.0);
                }
            }
        }
        (frame, mask)
    }

    #[test]
    fn empty_scene_auto_locks_clean_plate() {
        let (frame, mask) = frame_with(false, 160, 120);
        let mut model = BackgroundModel::new(160, 120);
        for i in 0..AUTO_LOCK_FRAMES {
            assert!(model.plate().is_none(), "not locked before the streak completes ({i})");
            model.observe(&frame, &mask, 1.0 / 30.0);
        }
        let plate = model.plate().expect("auto-locked");
        assert!(plate.clean);
        assert_eq!(plate.rgb, frame.data);
        assert_eq!(plate.coverage, 1.0);
        assert_eq!(model.lock_serial, 1);
    }

    #[test]
    fn person_blocks_auto_lock_until_an_empty_frame_arrives() {
        let (busy, busy_mask) = frame_with(true, 160, 120);
        let (empty, empty_mask) = frame_with(false, 160, 120);
        let mut model = BackgroundModel::new(160, 120);
        for _ in 0..20 {
            model.observe(&busy, &busy_mask, 1.0 / 30.0);
        }
        assert!(model.plate().is_none(), "a busy scene must not lock a plate");
        for _ in 0..AUTO_LOCK_FRAMES {
            model.observe(&empty, &empty_mask, 1.0 / 30.0);
        }
        let plate = model.plate().expect("locks after the empty-frame streak");
        assert!(plate.clean);
        assert_eq!(plate.rgb, empty.data);
    }

    #[test]
    fn manual_recapture_times_out_to_a_partial_plate() {
        let (busy, busy_mask) = frame_with(true, 160, 120);
        let mut model = BackgroundModel::new(160, 120);
        model.begin_recapture();
        assert_eq!(model.countdown, Some(MANUAL_COUNTDOWN));
        // Person never leaves; countdown expires after 3s.
        let mut t = 0.0;
        while t < MANUAL_COUNTDOWN - 0.05 {
            model.observe(&busy, &busy_mask, 0.1);
            t += 0.1;
            assert!(model.plate().is_none());
        }
        model.observe(&busy, &busy_mask, 0.1);
        let plate = model.plate().expect("partial plate locks at timeout");
        assert!(!plate.clean);
        // The conservative person region is a little wider than the raw stripe.
        assert!(plate.coverage > 0.35 && plate.coverage < 0.75, "background pixels outside the person region: {}", plate.coverage);
        // Outside the region: the real background color was observed.
        let i = (10 * 160 + 8) * 3;
        assert_eq!(&plate.rgb[i..i + 3], &[40, 90, 160]);
        // Inside the stripe: the plate is inpainted from the surrounding background colour,
        // never the person's own colour and never black.
        let j = (60 * 160 + 80) * 3;
        let px = [plate.rgb[j], plate.rgb[j + 1], plate.rgb[j + 2]];
        assert!(px[2] > px[0] + 20 && px[2] > 60, "fill should look like the blue background: {px:?}");
        assert_ne!(px, [200, 60, 40]);
    }

    #[test]
    fn empty_frame_during_countdown_locks_clean_immediately() {
        let (busy, busy_mask) = frame_with(true, 160, 120);
        let (empty, empty_mask) = frame_with(false, 160, 120);
        let mut model = BackgroundModel::new(160, 120);
        model.begin_recapture();
        model.observe(&busy, &busy_mask, 0.1);
        model.observe(&empty, &empty_mask, 0.1);
        let plate = model.plate().expect("locked");
        assert!(plate.clean);
        assert!(model.countdown.is_none());
        assert_eq!(plate.rgb, empty.data);
    }

    #[test]
    fn locked_plate_is_frozen() {
        let (empty, empty_mask) = frame_with(false, 160, 120);
        let (busy, busy_mask) = frame_with(true, 160, 120);
        let mut model = BackgroundModel::new(160, 120);
        for _ in 0..AUTO_LOCK_FRAMES {
            model.observe(&empty, &empty_mask, 0.033);
        }
        let before = model.plate().unwrap().rgb.clone();
        for _ in 0..10 {
            model.observe(&busy, &busy_mask, 0.033);
        }
        assert_eq!(model.plate().unwrap().rgb, before, "later frames must not alter a locked plate");
    }

    #[test]
    fn history_keeps_background_pixels_revealed_on_earlier_frames() {
        // 160x120 wall; a "person" block moves from left to right, so different parts of the
        // wall are observed on the two frames. The completed plate must reuse the earlier one.
        let (w, h) = (160usize, 120usize);
        let mut mask = Mask::new(w, h);
        let wall = RgbFrame::filled(w, h, [200, 190, 170]);
        let mut f1 = wall.clone();
        for y in 30..100 {
            for x in 20..70 {
                f1.set(x, y, [200, 40, 40]);
                mask.set(x, y, 1.0);
            }
        }
        let mut model = BackgroundModel::new(w, h);
        model.observe(&f1, &mask, 1.0 / 30.0);
        let mut mask2 = Mask::new(w, h);
        let mut f2 = wall.clone();
        for y in 30..100 {
            for x in 95..150 {
                f2.set(x, y, [40, 40, 200]);
                mask2.set(x, y, 1.0);
            }
        }
        model.observe(&f2, &mask2, 1.0 / 30.0);
        let plate = model.plate_from_history_with(Some((&f2, &mask2)));
        let px = |x: usize, y: usize| -> [u8; 3] {
            let i = (y * w + x) * 3;
            [plate.rgb[i], plate.rgb[i + 1], plate.rgb[i + 2]]
        };
        // Left region (hidden on frame 2, seen on frame 1) is wall, not the red block.
        assert_eq!(px(45, 60), [200, 190, 170], "history should keep earlier wall pixels");
        // Right region (visible on frame 2) is wall, not the blue block.
        assert_eq!(px(120, 60), [200, 190, 170]);
        // The current person block's area was never wall on either frame; it must be inpainted
        // to the wall colour, never left red or blue or black.
        let fill = px(45, 60); // left block area was hidden on frame 2 but seen on frame 1 -> wall
        assert_eq!(fill, [200, 190, 170]);
        // A pixel inside the *second* block that was hidden on frame 1 too would be inpainted
        // around the wall colour; check the seam region is not blue.
        let seam = px(88, 60);
        assert!(seam[2] < 220 && seam[0] > 120, "fill should be wall coloured, got {seam:?}");
    }

    #[test]
    fn inpaint_continues_a_gradient_and_adds_grain() {
        // Background is a horizontal gradient; a person block hides the middle.
        let (w, h) = (160usize, 120usize);
        let mut frame = RgbFrame::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let v = (60 + x * 120 / w) as u8;
                frame.set(x, y, [v, v, v]);
            }
        }
        let mut mask = Mask::new(w, h);
        for y in 40..90 {
            for x in 60..100 {
                frame.set(x, y, [240, 30, 30]);
                mask.set(x, y, 1.0);
            }
        }
        let plate = complete_plate(&frame, &mask);
        // A pixel deep inside the removed region should follow the known horizontal gradient
        // (x=80 -> value ~120), not the person's red and not a flat blur.
        let px = |x: usize, y: usize| -> [u8; 3] {
            let i = (y * w + x) * 3;
            [plate.rgb[i], plate.rgb[i + 1], plate.rgb[i + 2]]
        };
        let mid = px(80, 65);
        let expected = 60 + 80 * 120 / 160; // 120
        assert!((mid[0] as i32 - expected).abs() < 18, "inpainted value {mid:?}, expected ~{expected}");
        assert!(mid[0] > 90 && mid[0] < 150 && mid[2] < 160);
        // The gradient is continuous across the old silhouette boundary.
        let left = px(58, 65);
        let inside_left = px(66, 65);
        assert!((inside_left[0] as i32 - left[0] as i32).abs() < 25, "seam: {left:?} vs {inside_left:?}");
        // Filled pixels carry matched sensor grain: they do not all sit exactly on the smooth
        // gradient line v(x) = 60 + 0.75 x.
        let mut off_line = 0;
        for x in 68..92 {
            let expected = 60.0 + 0.75 * x as f32;
            let val = px(x, 60)[0] as f32;
            if (val - expected).abs() >= 0.6 {
                off_line += 1;
            }
        }
        assert!(off_line >= 2, "expected sensor grain in the inpainted area (off-line pixels: {off_line})");
    }
}
