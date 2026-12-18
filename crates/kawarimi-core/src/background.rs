//! Clean background plate capture.
//!
//! The substitution effect needs the room *without* the person. The model watches every frame:
//!
//! * if the scene looks empty it locks the frame as a clean plate automatically;
//! * while a person is in view it keeps collecting background pixels outside the person matte;
//! * the user can request a recapture: a short countdown asks them to step out of frame, the
//!   first empty frame is locked clean, and if the countdown expires anyway the collected
//!   background pixels are completed with a soft blur fill so the effect still works.

use crate::frame::{Mask, RgbFrame};

/// Person coverage below which the scene counts as empty.
pub const EMPTY_COVERAGE: f32 = 0.045;
/// Matte values below this are treated as background when collecting pixels.
pub const BG_PIXEL_THRESHOLD: f32 = 0.25;
/// Consecutive empty frames needed to auto-lock a clean plate.
pub const AUTO_LOCK_FRAMES: u32 = 3;
/// Manual recapture countdown, in seconds.
pub const MANUAL_COUNTDOWN: f32 = 3.0;

#[derive(Clone, Debug)]
pub struct BackgroundPlate {
    pub width: usize,
    pub height: usize,
    /// Complete RGB background (observed pixels plus blur-fill for any unseen ones).
    pub rgb: Vec<u8>,
    /// Fraction of pixels that were genuinely observed as background.
    pub coverage: f32,
    /// True when the plate came from an empty scene (or nearly full observation).
    pub clean: bool,
}

impl BackgroundPlate {
    /// A clean plate from a full background frame.
    pub fn from_clean(frame: &RgbFrame) -> Self {
        Self {
            width: frame.width,
            height: frame.height,
            rgb: frame.data.clone(),
            coverage: 1.0,
            clean: true,
        }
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

    fn observe(&mut self, frame: &RgbFrame, mask: &Mask) {
        let n = (frame.width * frame.height).min(mask.data.len());
        for i in 0..n {
            if mask.data[i] < BG_PIXEL_THRESHOLD {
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
    /// Latest frame seen (used for blur-fill when a plate is completed partially).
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
        let region = mask.conservative(((self.height / 40).max(6)).min(16));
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
        let w = self.width;
        let h = self.height;
        let total = w * h;
        let mut rgb = vec![0u8; total * 3];
        let mut filled_any = 0usize;
        if let Some(last) = &self.last_frame {
            let fill = bleed_fill(last, &self.acc.filled);
            rgb.copy_from_slice(&fill);
        }
        for i in 0..total {
            if self.acc.filled[i] {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&self.acc.rgb[i * 3..i * 3 + 3]);
                filled_any += 1;
            }
        }
        let coverage = filled_any as f32 / total.max(1) as f32;
        self.plate = Some(BackgroundPlate { width: w, height: h, rgb, coverage, clean: coverage > 0.92 });
        self.countdown = None;
        self.empty_streak = 0;
        self.lock_serial += 1;
    }
}

/// Fill unknown pixels by bleeding the colours of known background pixels inward on a coarse
/// grid, then smoothing and upsampling. Gives a plausible room-coloured plate when no clean
/// frame was captured (no blurry ghost of the person).
fn bleed_fill(frame: &RgbFrame, filled: &[bool]) -> Vec<u8> {
    let (w, h) = (frame.width.max(1), frame.height.max(1));
    let gw = 80usize.min(w).max(1);
    let gh = ((h * gw) / w).max(1);
    let mut sum = vec![[0.0f64; 3]; gw * gh];
    let mut cnt = vec![0u32; gw * gh];
    for y in 0..h {
        let gy = (y * gh) / h;
        for x in 0..w {
            let i = y * frame.width + x;
            if i < filled.len() && filled[i] {
                let gx = (x * gw) / w;
                let gi = gy * gw + gx;
                let p = frame.get(x, y);
                for c in 0..3 {
                    sum[gi][c] += p[c] as f64;
                }
                cnt[gi] += 1;
            }
        }
    }
    let mut known: Vec<bool> = cnt.iter().map(|&c| c > 0).collect();
    let mut col: Vec<[f32; 3]> = sum
        .iter()
        .zip(cnt.iter())
        .map(|(s, &c)| {
            if c > 0 {
                [(s[0] / c as f64) as f32 / 255.0, (s[1] / c as f64) as f32 / 255.0, (s[2] / c as f64) as f32 / 255.0]
            } else {
                [0.0; 3]
            }
        })
        .collect();
    if !known.iter().any(|&k| k) {
        for c in col.iter_mut() {
            *c = [0.08, 0.09, 0.11];
        }
        known.fill(true);
    }
    // Iterative inward bleed on the coarse grid (8-neighbour average of known cells).
    let mut pass = 0usize;
    while known.iter().any(|&k| !k) && pass < gw + gh {
        let mut next_known = known.clone();
        let mut next_col = col.clone();
        let mut changed = false;
        for gy in 0..gh {
            for gx in 0..gw {
                let gi = gy * gw + gx;
                if known[gi] {
                    continue;
                }
                let mut acc = [0.0f32; 3];
                let mut n = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = gx as i32 + dx;
                        let ny = gy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= gw as i32 || ny >= gh as i32 {
                            continue;
                        }
                        let ni = ny as usize * gw + nx as usize;
                        if known[ni] {
                            for c in 0..3 {
                                acc[c] += col[ni][c];
                            }
                            n += 1.0;
                        }
                    }
                }
                if n > 0.0 {
                    next_col[gi] = [acc[0] / n, acc[1] / n, acc[2] / n];
                    next_known[gi] = true;
                    changed = true;
                }
            }
        }
        known = next_known;
        col = next_col;
        if !changed {
            break;
        }
        pass += 1;
    }
    // Smooth the coarse result so the gradient reads as a soft backdrop.
    for _ in 0..7 {
        let prev = col.clone();
        for gy in 0..gh {
            for gx in 0..gw {
                let mut acc = [0.0f32; 3];
                let mut n = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = (gx as i32 + dx).clamp(0, gw as i32 - 1) as usize;
                        let ny = (gy as i32 + dy).clamp(0, gh as i32 - 1) as usize;
                        let p = prev[ny * gw + nx];
                        for c in 0..3 {
                            acc[c] += p[c];
                        }
                        n += 1.0;
                    }
                }
                col[gy * gw + gx] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    // Bilinear upsample to the full frame.
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * gh as f32 / h as f32 - 0.5).clamp(0.0, gh as f32 - 1.0);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(gh - 1);
        let wy = fy - y0 as f32;
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * gw as f32 / w as f32 - 0.5).clamp(0.0, gw as f32 - 1.0);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(gw - 1);
            let wx = fx - x0 as f32;
            for c in 0..3 {
                let top = col[y0 * gw + x0][c] * (1.0 - wx) + col[y0 * gw + x1][c] * wx;
                let bot = col[y1 * gw + x0][c] * (1.0 - wx) + col[y1 * gw + x1][c] * wx;
                let v = top * (1.0 - wy) + bot * wy;
                out[(y * w + x) * 3 + c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Build a complete plate from observed background pixels; unseen pixels are filled by bleeding
/// the surrounding room colours inward (used when no clean frame was captured).
pub fn complete_plate(frame: &RgbFrame, mask: &Mask) -> BackgroundPlate {
    let w = frame.width;
    let h = frame.height;
    let total = w * h;
    let region = mask.conservative(((h / 40).max(6)).min(16));
    let mut filled = vec![false; total];
    let mut count = 0usize;
    for i in 0..total {
        if region.data.get(i).copied().unwrap_or(0.0) < BG_PIXEL_THRESHOLD {
            filled[i] = true;
            count += 1;
        }
    }
    let fill = bleed_fill(frame, &filled);
    let mut rgb = fill;
    for i in 0..total {
        if filled[i] {
            rgb[i * 3..i * 3 + 3].copy_from_slice(&frame.data[i * 3..i * 3 + 3]);
        }
    }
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
        let (frame, mask) = frame_with(false, 40, 30);
        let mut model = BackgroundModel::new(40, 30);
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
        let (busy, busy_mask) = frame_with(true, 40, 30);
        let (empty, empty_mask) = frame_with(false, 40, 30);
        let mut model = BackgroundModel::new(40, 30);
        for _ in 0..20 {
            model.observe(&busy, &busy_mask, 1.0 / 30.0);
        }
        assert!(model.plate().is_none(), "a busy scene must not lock a plate");
        assert!(model.is_locked() == false);
        for _ in 0..AUTO_LOCK_FRAMES {
            model.observe(&empty, &empty_mask, 1.0 / 30.0);
        }
        let plate = model.plate().expect("locks after the empty-frame streak");
        assert!(plate.clean);
        assert_eq!(plate.rgb, empty.data);
    }

    #[test]
    fn manual_recapture_times_out_to_a_partial_plate() {
        let (busy, busy_mask) = frame_with(true, 40, 30);
        let mut model = BackgroundModel::new(40, 30);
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
        assert!(plate.coverage > 0.3 && plate.coverage < 0.65, "background pixels outside the person region: {}", plate.coverage);
        // Outside the stripe: the real background color was observed.
        let i = (5 * 40 + 4) * 3;
        assert_eq!(&plate.rgb[i..i + 3], &[40, 90, 160]);
        // Inside the stripe: the plate bleeds the surrounding background colour inward, never
        // the person's own colour and never black.
        let j = (15 * 40 + 20) * 3;
        let px = [plate.rgb[j], plate.rgb[j + 1], plate.rgb[j + 2]];
        assert!(px[2] > px[0] + 20 && px[2] > 60, "fill should look like the blue background: {px:?}");
        assert_ne!(px, [200, 60, 40]);
    }

    #[test]
    fn empty_frame_during_countdown_locks_clean_immediately() {
        let (busy, busy_mask) = frame_with(true, 40, 30);
        let (empty, empty_mask) = frame_with(false, 40, 30);
        let mut model = BackgroundModel::new(40, 30);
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
        let (empty, empty_mask) = frame_with(false, 40, 30);
        let (busy, busy_mask) = frame_with(true, 40, 30);
        let mut model = BackgroundModel::new(40, 30);
        for _ in 0..AUTO_LOCK_FRAMES {
            model.observe(&empty, &empty_mask, 0.033);
        }
        let before = model.plate().unwrap().rgb.clone();
        for _ in 0..10 {
            model.observe(&busy, &busy_mask, 0.033);
        }
        assert_eq!(model.plate().unwrap().rgb, before, "later frames must not alter a locked plate");
    }
}
