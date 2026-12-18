//! Shadow-clones effect ("Kage Bunshin"): cutouts of the person pop in one after another
//! across the screen with cel poof puffs, fill the frame, then vanish in a full-frame burst
//! of cel-shaded smoke that reveals the live feed again.
//!
//! Everything is analytic in the effect time `t` (no per-frame particle state), so the same
//! seed renders the same frames.

use crate::draw::{ease_out_back, hash2, Canvas};
use crate::effect::{
    draw_cloud, shift_frame, ComposeInput, CLONE_BURST_SHOCK_LEN, CLONE_BURST_START,
};
use crate::frame::{smoothstep, Mask, RgbFrame};

pub(crate) const SLOT_COLS: usize = 3;
pub(crate) const SLOT_ROWS: usize = 3;
pub(crate) const CLONE_SLOTS: usize = SLOT_COLS * SLOT_ROWS;

/// First clone starts popping in at this time.
pub(crate) const CLONE_SPAWN_START: f32 = 0.12;
/// Stagger between consecutive clones (~0.22 s -> the last one starts around 1.88 s).
pub(crate) const CLONE_SPAWN_STEP: f32 = 0.22;
/// Springy pop-in duration per clone.
pub(crate) const CLONE_POP_TIME: f32 = 0.22;
/// Life of a spawn puff / residual wisp.
const POOF_LIFE: f32 = 0.50;

/// Deterministic grid slot for one clone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CloneSlot {
    pub col: usize,
    /// Normalized frame-space center of the clone.
    pub cx: f32,
    pub cy: f32,
    /// Time when the clone starts popping in.
    pub spawn: f32,
    /// Clone height as a fraction of frame height (~0.62..0.78).
    pub height_frac: f32,
    pub flip: bool,
    pub rot: f32,
    pub seed: u32,
}

/// Build the 9 clone slots (3x3 grid spread across the whole frame) with deterministic
/// spawn order, scale, flip, rotation and jitter derived from `seed`.
pub(crate) fn clone_slots(seed: u32) -> [CloneSlot; CLONE_SLOTS] {
    let base = seed.wrapping_mul(0x9e37_79b9);
    let h = |i: u32, k: u32| -> f32 {
        hash2(base.wrapping_add(i.wrapping_mul(257)).wrapping_add(k.wrapping_mul(17)) as i32, 733 + k as i32 * 31)
    };
    // Shuffle ranks by sorting on a seed-dependent hash key.
    let mut keys: Vec<(f32, usize)> = (0..CLONE_SLOTS)
        .map(|i| (hash2(base.wrapping_add(i as u32 * 97) as i32, 101), i))
        .collect();
    keys.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    let mut rank = [0usize; CLONE_SLOTS];
    for (r, &(_, i)) in keys.iter().enumerate() {
        rank[i] = r;
    }
    let col_x = [0.12f32, 0.50, 0.88];
    let row_y = [0.22f32, 0.56, 0.90];
    std::array::from_fn(|i| {
        let iu = i as u32;
        let col = i % SLOT_COLS;
        let row = i / SLOT_COLS;
        let spawn = CLONE_SPAWN_START + rank[i] as f32 * CLONE_SPAWN_STEP + h(iu, 1) * 0.02;
        let height_frac = 0.70 * (0.89 + 0.22 * h(iu, 2));
        let flip = h(iu, 3) > 0.5;
        let rot = (h(iu, 4) - 0.5) * 0.12;
        let cx = col_x[col] + (h(iu, 5) - 0.5) * 0.02;
        let cy = row_y[row] + (h(iu, 6) - 0.5) * 0.02;
        CloneSlot {
            col,
            cx,
            cy,
            spawn,
            height_frac,
            flip,
            rot,
            seed: base.wrapping_add(iu.wrapping_mul(7919)),
        }
    })
}

/// Cropped person cutout with normal and horizontally flipped copies.
struct Cutout {
    normal: Canvas,
    flipped: Canvas,
    /// Source bottom-center anchor inside the cutout canvas.
    anchor: [f32; 2],
}

fn flip_canvas_h(src: &Canvas) -> Canvas {
    let mut out = Canvas::new(src.w, src.h);
    for y in 0..src.h {
        for x in 0..src.w {
            out.px[y * src.w + x] = src.px[y * src.w + (src.w - 1 - x)];
        }
    }
    out
}

fn ellipse_alpha(x: usize, y: usize, w: usize, h: usize) -> f32 {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let rx = (w as f32 * 0.20).max(4.0);
    let ry = (h as f32 * 0.40).max(4.0);
    let dx = (x as f32 + 0.5 - cx) / rx;
    let dy = (y as f32 + 0.5 - cy) / ry;
    let d = ((dx * dx + dy * dy).sqrt() - 1.0) * rx.min(ry);
    (0.5 - d).clamp(0.0, 1.0)
}

fn ellipse_bounds(w: usize, h: usize) -> (usize, usize, usize, usize) {
    let rx = (w as f32 * 0.20).max(4.0) + 2.0;
    let ry = (h as f32 * 0.40).max(4.0) + 2.0;
    let x0 = (w as f32 * 0.5 - rx).floor().max(0.0) as usize;
    let x1 = (w as f32 * 0.5 + rx).ceil().clamp(0.0, w as f32) as usize;
    let y0 = (h as f32 * 0.5 - ry).floor().max(0.0) as usize;
    let y1 = (h as f32 * 0.5 + ry).ceil().clamp(0.0, h as f32) as usize;
    (x0, y0, x1.max(x0 + 1).min(w), y1.max(y0 + 1).min(h))
}

/// Build the clone cutout from the live frame and person matte (or a centred ellipse when
/// the matte is missing/wrong-sized). Pixels are premultiplied straight from the frame RGB.
fn build_cutout(frame: &RgbFrame, matte: Option<&Mask>) -> Option<Cutout> {
    let w = frame.width;
    let h = frame.height;
    if w == 0 || h == 0 {
        return None;
    }
    let (bx0, by0, bx1, by1) = match matte.and_then(|m| m.bbox(0.25)) {
        Some(bb) => {
            let x0 = (bb.x0.floor().max(0.0) as usize).min(w - 1);
            let y0 = (bb.y0.floor().max(0.0) as usize).min(h - 1);
            let x1 = (bb.x1.ceil().clamp(0.0, w as f32) as usize).max(x0 + 1);
            let y1 = (bb.y1.ceil().clamp(0.0, h as f32) as usize).max(y0 + 1);
            (x0, y0, x1, y1)
        }
        None => ellipse_bounds(w, h),
    };
    let cw = bx1.saturating_sub(bx0);
    let ch = by1.saturating_sub(by0);
    if cw == 0 || ch == 0 {
        return None;
    }
    let mut normal = Canvas::new(cw, ch);
    for y in 0..ch {
        let sy = by0 + y;
        for x in 0..cw {
            let sx = bx0 + x;
            let a = match matte {
                Some(m) => m.get(sx, sy).clamp(0.0, 1.0),
                None => ellipse_alpha(sx, sy, w, h),
            };
            if a <= 0.0005 {
                continue;
            }
            let rgb = frame.get(sx, sy);
            normal.px[y * cw + x] = [
                rgb[0] as f32 / 255.0 * a,
                rgb[1] as f32 / 255.0 * a,
                rgb[2] as f32 / 255.0 * a,
                a,
            ];
        }
    }
    let flipped = flip_canvas_h(&normal);
    Some(Cutout {
        normal,
        flipped,
        anchor: [cw as f32 * 0.5, ch as f32],
    })
}

/// Render one active frame of the shadow-clones effect into `out`.
/// `layer` and `scratch` are the compositor's reusable buffers.
pub(crate) fn compose_clones(
    input: &ComposeInput,
    layer: &mut Canvas,
    scratch: &mut Vec<u8>,
    out: &mut RgbFrame,
) {
    let w = input.frame.width;
    let h = input.frame.height;
    if w == 0 || h == 0 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let scale = hf / 480.0;
    let fx = input.fx;
    let t = fx.t;

    // 1. Build the person matte once (used both for plate replacement and the cutout).
    let radius = ((hf / 105.0).round() as usize).clamp(3, 10);
    let matte: Option<Mask> = match input.mask {
        Some(m) if m.width == w && m.height == h => Some(m.cover_matte(radius)),
        _ => None,
    };

    // 2. Replace the live person with the background plate from the start; the cover fades
    //    back to the live frame during the final smoke.
    if let (Some(m), Some(plate)) = (matte.as_ref(), input.plate) {
        if plate.width == w && plate.height == h {
            let cover = fx.cover();
            if cover > 0.001 {
                for i in 0..w * h {
                    let a = m.data[i] * cover;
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
    }

    let cutout = build_cutout(input.frame, matte.as_ref());
    let slots = clone_slots(fx.seed);
    let clones_alpha = fx.log_alpha();

    layer.clear();

    // Background smoke wisps behind the clone army.
    draw_ambient_smoke(layer, wf, hf, t, fx.seed, false);

    // 3. Clones row by row (top rows behind, bottom rows in front) with spawn poof clouds.
    for row in 0..SLOT_ROWS {
        for col in 0..SLOT_COLS {
            let slot = &slots[row * SLOT_COLS + col];
            draw_spawn_poof(layer, slot, wf, hf, t, false);
            if let Some(cut) = cutout.as_ref() {
                draw_clone(layer, cut, slot, wf, hf, t, clones_alpha);
            }
            draw_spawn_poof(layer, slot, wf, hf, t, true);
        }
    }

    // Foreground wisps, full-screen stage glint, final big smoke burst.
    draw_ambient_smoke(layer, wf, hf, t, fx.seed, true);
    draw_stage_glint(layer, wf, hf, t, fx.seed);
    draw_smoke_burst(layer, wf, hf, t, fx.seed, scale);

    // Full-frame flash (intro + burst).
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

    // 4. Camera shake (short intro + burst jolt).
    let [sx, sy] = fx.shake_px(hf);
    let dx = sx.round() as i32;
    let dy = sy.round() as i32;
    if dx != 0 || dy != 0 {
        shift_frame(out, dx, dy, scratch);
    }
}

/// Draw one clone cutout at its grid slot, with springy pop-in and exit fade.
fn draw_clone(layer: &mut Canvas, cut: &Cutout, slot: &CloneSlot, wf: f32, hf: f32, t: f32, fade: f32) {
    let age = t - slot.spawn;
    if age <= 0.0 || fade <= 0.004 {
        return;
    }
    let pop_u = (age / CLONE_POP_TIME).clamp(0.0, 1.0);
    let pop = ease_out_back(pop_u, 1.85);
    let alpha = smoothstep(0.0, 0.045, age) * fade;
    if pop <= 0.01 || alpha <= 0.004 {
        return;
    }
    let clone_h = slot.height_frac * hf;
    let src = if slot.flip { &cut.flipped } else { &cut.normal };
    let scale = clone_h / src.h.max(1) as f32;
    // Tiny hold wobble once the pop has settled.
    let settled = smoothstep(0.30, 0.50, age);
    let wiggle = 0.012 * (t * 5.2 + (slot.seed & 255) as f32 * 0.07).sin() * settled;
    let bob = -2.0 * scale * (0.5 + 0.5 * (t * 4.4 + slot.col as f32 * 1.7).sin()) * settled;
    let anchor_dst = [slot.cx * wf, slot.cy * hf + clone_h * 0.5 + bob];
    layer.blit_transformed(src, anchor_dst, cut.anchor, scale * pop, slot.rot + wiggle, alpha);
}

/// Cel poof puffs at a clone's base when it spawns: one big puff behind the clone, two small
/// side puffs plus a rising residual wisp in front.
fn draw_spawn_poof(layer: &mut Canvas, slot: &CloneSlot, wf: f32, hf: f32, t: f32, front: bool) {
    let age = t - slot.spawn;
    if age <= 0.0 || age >= POOF_LIFE + 0.10 {
        return;
    }
    let base = slot.seed;
    let hsh = |k: u32| hash2(base.wrapping_add(k.wrapping_mul(131)) as i32, 157);
    let bw = slot.height_frac * hf * 0.50; // rough half-width of the clone
    let bx = slot.cx * wf;
    let by = slot.cy * hf + slot.height_frac * hf * 0.5;
    if !front {
        // Main puffy cloud behind the clone base.
        let u = (age / POOF_LIFE).clamp(0.0, 1.0);
        if u < 1.0 {
            let pop = ease_out_back((age / 0.15).clamp(0.0, 1.0), 1.6);
            let r = 0.115 * hf * (0.86 + 0.28 * hsh(1)) * pop * (0.85 + 0.35 * u);
            let alpha = smoothstep(0.0, 0.05, u) * (1.0 - smoothstep(0.48, 0.98, u));
            let cx = bx + (hsh(2) - 0.5) * 0.06 * hf;
            let cy = by - 0.025 * hf - 0.065 * hf * u;
            draw_cloud(layer, cx, cy, r, (hsh(3) - 0.5) * 0.6 + 0.5 * u, alpha * 0.96, base ^ 0xabc1);
        }
    } else {
        // Two small side puffs at the feet.
        for (i, side) in [-1.0f32, 1.0f32].into_iter().enumerate() {
            let delay = 0.035 + 0.03 * i as f32;
            let a = age - delay;
            if a <= 0.0 || a >= POOF_LIFE {
                continue;
            }
            let u = a / POOF_LIFE;
            let pop = ease_out_back((a / 0.15).clamp(0.0, 1.0), 1.6);
            let r = 0.072 * hf * (0.9 + 0.22 * hsh(4 + i as u32)) * pop * (0.85 + 0.30 * u);
            let cx = bx + side * bw * (0.62 + 0.30 * u) + (hsh(6) - 0.5) * 0.03 * hf;
            let cy = by - 0.04 * hf - 0.05 * hf * u + side * 0.012 * hf;
            let alpha = smoothstep(0.0, 0.06, u) * (1.0 - smoothstep(0.42, 0.96, u));
            draw_cloud(layer, cx, cy, r, (hsh(7 + i as u32) - 0.5) * 0.7 + side * u * 0.5, alpha * 0.9, base ^ (0x51ed + i as u32));
        }
        // Residual smoke wisp drifting up and fading (~0.45 s after the puff).
        let a = age - 0.10;
        if a > 0.0 && a < 0.46 {
            let u = a / 0.46;
            let pop = ease_out_back((a / 0.14).clamp(0.0, 1.0), 1.4);
            let r = 0.058 * hf * pop * (0.8 + 0.5 * u);
            let cx = bx + (hsh(9) - 0.5) * 0.16 * hf + (hsh(10) - 0.5) * 0.05 * hf * u;
            let cy = by - 0.08 * hf - 0.11 * hf * u;
            let alpha = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.40, 0.96, u)) * 0.62;
            draw_cloud(layer, cx, cy, r, (hsh(11) - 0.5) * 0.8 + u * 0.6, alpha, base ^ 0x77aa);
        }
    }
}

/// Small smoke wisps drifting across the screen while the clone army accumulates.
fn draw_ambient_smoke(layer: &mut Canvas, wf: f32, hf: f32, t: f32, seed: u32, front: bool) {
    const N: usize = 10;
    for i in 0..N {
        if (i % 2 == 1) != front {
            continue;
        }
        let base = seed
            .wrapping_mul(0x85eb_ca6b)
            .wrapping_add((i as u32).wrapping_mul(0x9e37_79b9));
        let hsh = |k: u32| hash2(base.wrapping_add(k * 131) as i32, 419 + if front { 17 } else { 0 });
        let spawn = 0.10 + hsh(1) * 1.70;
        let life = 0.72 + 0.32 * hsh(2);
        let age = t - spawn;
        if age <= 0.0 || age >= life {
            continue;
        }
        let u = age / life;
        let pop = ease_out_back((age / 0.20).clamp(0.0, 1.0), 1.5);
        let x0 = (0.07 + 0.86 * hsh(3)) * wf;
        let y0 = (0.18 + 0.70 * hsh(4)) * hf;
        let drift_x = (hsh(5) - 0.5) * 0.20 * hf;
        let x = x0 + drift_x * u;
        let y = y0 - 0.10 * hf * u;
        let r = (0.050 + 0.036 * hsh(6)) * hf * pop * (0.85 + 0.30 * u);
        let alpha = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.55, 0.98, u)) * 0.78;
        draw_cloud(layer, x, y, r, (hsh(7) - 0.5) * 0.8 + u * 0.5, alpha, base ^ 0x51ed);
    }
}

/// Brief diagonal shade glint + sparkles once the clone army has filled the frame.
fn draw_stage_glint(layer: &mut Canvas, wf: f32, hf: f32, t: f32, seed: u32) {
    let start = 2.06;
    let len = 0.30;
    if t <= start || t >= start + len {
        return;
    }
    let u = (t - start) / len;
    let alpha = (1.0 - (2.0 * u - 1.0).abs()).clamp(0.0, 1.0).powf(1.5);
    if alpha <= 0.01 {
        return;
    }
    let scale = (hf / 480.0).max(0.8);
    let x0 = -0.25 * wf + u * 1.5 * wf;
    let slant = 0.35 * hf;
    layer.line(x0, 0.0, x0 + slant, hf, 24.0 * scale, [1.0, 0.98, 0.90], alpha * 0.10);
    layer.line(x0, 0.0, x0 + slant, hf, 10.0 * scale, [1.0, 1.0, 0.96], alpha * 0.24);
    for i in 0..5u32 {
        let base = seed.wrapping_mul(53).wrapping_add(i * 97);
        let hsh = |k: u32| hash2(base.wrapping_add(k) as i32, 613);
        let sx = (0.08 + 0.84 * hsh(1)) * wf;
        let sy = (0.08 + 0.84 * hsh(2)) * hf;
        let r = (5.0 + 6.0 * hsh(3)) * scale * alpha;
        let tw = alpha * 0.80;
        layer.line(sx - r * 2.2, sy, sx + r * 2.2, sy, r * 0.42, [1.0, 0.99, 0.92], tw);
        layer.line(sx, sy - r * 2.2, sx, sy + r * 2.2, r * 0.42, [1.0, 0.99, 0.92], tw);
        layer.circle(sx, sy, r * 0.45, [1.0, 1.0, 0.95], tw);
    }
}

/// Full-frame cel smoke burst: a 4x3 grid of large poof clouds that pop over the clones and
/// then expand/drift up while fading, revealing the live frame.
fn draw_smoke_burst(layer: &mut Canvas, wf: f32, hf: f32, t: f32, seed: u32, scale: f32) {
    // Shockwave ring at the burst instant.
    let ring_u = (t - CLONE_BURST_START) / CLONE_BURST_SHOCK_LEN;
    if ring_u > 0.0 && ring_u < 1.0 {
        let e = 1.0 - (1.0 - ring_u).powi(3);
        let r = (0.06 + 0.62 * e) * hf;
        let thickness = (8.0 * (1.0 - ring_u) + 1.5) * scale.max(0.8);
        layer.ring(wf * 0.5, hf * 0.52, r, thickness, [1.0, 0.92, 0.72], (1.0 - ring_u).powi(2) * 0.55);
    }
    const COLS: usize = 4;
    const ROWS: usize = 3;
    let base = seed.wrapping_mul(0xc2b2_ae35);
    for row in 0..ROWS {
        for col in 0..COLS {
            let i = (row * COLS + col) as u32;
            let hsh = |k: u32| hash2(base.wrapping_add(i.wrapping_mul(257)).wrapping_add(k * 31) as i32, 887);
            let spawn = CLONE_BURST_START + hsh(1) * 0.09;
            let life = 0.54 + 0.08 * hsh(2);
            let age = t - spawn;
            if age <= 0.0 || age >= life {
                continue;
            }
            let u = age / life;
            let pop = ease_out_back((age / 0.16).clamp(0.0, 1.0), 1.35);
            let ease = 1.0 - (1.0 - u).powf(2.1);
            let stagger = if row % 2 == 1 { 0.035 } else { -0.015 };
            let cx = ((col as f32 + 0.5) / COLS as f32 + stagger + (hsh(3) - 0.5) * 0.08) * wf;
            let cy = ((row as f32 + 0.5) / ROWS as f32 + (hsh(4) - 0.5) * 0.07 - 0.05 * ease) * hf;
            let radius = 0.40 * hf * (0.92 + 0.16 * hsh(5)) * pop * (0.88 + 0.30 * ease);
            let alpha = smoothstep(0.0, 0.05, age) * (1.0 - smoothstep(life * 0.55, life * 0.98, age));
            if alpha <= 0.01 || radius <= 3.0 {
                continue;
            }
            draw_cloud(
                layer,
                cx,
                cy,
                radius,
                (hsh(6) - 0.5) * 0.5 + age * 0.25,
                alpha,
                base.wrapping_add(i.wrapping_mul(977)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::{Compositor, ComposeInput, EffectMode, KawarimiEffect, FX_DURATION};
    use crate::frame::RgbFrame;

    fn scene(w: usize, h: usize) -> (RgbFrame, RgbFrame, Mask) {
        let mut live = RgbFrame::filled(w, h, [30, 60, 120]); // blue room
        let mut mask = Mask::new(w, h);
        // Distinctive orange person block in the middle.
        for y in h / 5..h * 9 / 10 {
            for x in w / 3..w * 2 / 3 {
                live.set(x, y, [230, 90, 60]);
                mask.set(x, y, 1.0);
            }
        }
        let plate = RgbFrame::filled(w, h, [210, 180, 140]); // beige plate
        (live, plate, mask)
    }

    fn mean_abs_diff(a: &RgbFrame, b: &RgbFrame) -> f32 {
        let sum: u64 = a
            .data
            .iter()
            .zip(b.data.iter())
            .map(|(&x, &y)| (x as i32 - y as i32).unsigned_abs() as u64)
            .sum();
        sum as f32 / a.data.len() as f32
    }

    fn is_person_px(p: [u8; 3]) -> bool {
        p[0] > 180 && p[1] > 50 && p[1] < 140 && p[2] < 110 && p[0] as i32 - p[1] as i32 > 80
    }

    fn person_pixel_count(frame: &RgbFrame) -> usize {
        let mut n = 0;
        for y in 0..frame.height {
            for x in 0..frame.width {
                if is_person_px(frame.get(x, y)) {
                    n += 1;
                }
            }
        }
        n
    }

    fn is_smoke_px(p: [u8; 3]) -> bool {
        let mx = p[0].max(p[1]).max(p[2]);
        let mn = p[0].min(p[1]).min(p[2]);
        mn > 150 && mx - mn < 45
    }

    fn smoke_pixel_count(frame: &RgbFrame) -> usize {
        let mut n = 0;
        for y in 0..frame.height {
            for x in 0..frame.width {
                if is_smoke_px(frame.get(x, y)) {
                    n += 1;
                }
            }
        }
        n
    }

    fn render_at(comp: &mut Compositor, live: &RgbFrame, plate: &RgbFrame, mask: &Mask, fx: &mut KawarimiEffect, t: f32) -> RgbFrame {
        fx.t = t;
        let mut out = RgbFrame::new(live.width, live.height);
        let input = ComposeInput {
            frame: live,
            mask: Some(mask),
            hands: &[],
            seal: None,
            clone_seal: None,
            plate: Some(plate),
            fx,
        };
        comp.compose(&input, &mut out);
        out
    }

    #[test]
    fn trigger_clones_sets_mode_duration_and_substitution_trigger_resets_it() {
        let (_, _, mask) = scene(160, 120);
        let mut fx = KawarimiEffect::new();
        assert_eq!(fx.mode, EffectMode::Substitution);
        assert!(!fx.is_clones());
        assert_eq!(fx.duration, FX_DURATION);
        assert_eq!(KawarimiEffect::CLONE_FX_DURATION, 3.6);

        fx.trigger_clones(&mask, 5);
        assert!(fx.active);
        assert_eq!(fx.mode, EffectMode::ShadowClones);
        assert!(fx.is_clones());
        assert_eq!(fx.t, 0.0);
        assert_eq!(fx.duration, KawarimiEffect::CLONE_FX_DURATION);
        assert_eq!(fx.seed, 5);
        // Person block spans x in [w/3, 2w/3], y in [h/5, 9h/10] -> normalized center (0.5, 0.55).
        assert!((fx.anchor[0] - 0.5).abs() < 0.02, "anchor x {:?}", fx.anchor);
        assert!((fx.anchor[1] - 0.55).abs() < 0.02, "anchor y {:?}", fx.anchor);
        assert!(fx.log_height > 0.25 && fx.log_height < 0.85, "height {}", fx.log_height);
        assert!(fx.update(0.15));
        assert!((fx.t - 0.15).abs() < 1e-5);

        // Empty mask still triggers with a default anchor.
        let empty = Mask::new(160, 120);
        let mut fx_empty = KawarimiEffect::new();
        fx_empty.trigger_clones(&empty, 6);
        assert!(fx_empty.active && fx_empty.is_clones());
        assert_eq!(fx_empty.anchor, [0.5, 0.5]);

        // Finishing deactivates the effect.
        assert!(!fx.update(KawarimiEffect::CLONE_FX_DURATION));
        assert!(!fx.active);
        assert_eq!(fx.t, 0.0);

        // A later substitution trigger switches the mode and duration back.
        fx.trigger_for_mask(&mask, 9);
        assert!(fx.active);
        assert_eq!(fx.mode, EffectMode::Substitution);
        assert!(!fx.is_clones());
        assert_eq!(fx.duration, FX_DURATION);
        assert!(fx.anchor[1] > 0.85, "substitution anchor near person base: {:?}", fx.anchor);

        // And an explicit trigger resets clone mode too.
        fx.trigger_clones(&mask, 10);
        assert!(fx.is_clones());
        fx.trigger([0.5, 0.9], 0.5, 11);
        assert_eq!(fx.mode, EffectMode::Substitution);
        assert_eq!(fx.duration, FX_DURATION);
        assert!(!fx.is_clones());
    }

    #[test]
    fn clone_curves_are_safe_and_match_the_timeline() {
        let (_, _, mask) = scene(160, 120);
        let mut fx = KawarimiEffect::new();
        fx.trigger_clones(&mask, 7);

        fx.t = 0.0;
        assert!(fx.flash_alpha() > 0.4, "intro flash");
        assert_eq!(fx.cover(), 0.0);
        fx.t = 0.01;
        let s = fx.shake_px(480.0);
        assert!(s[0].abs() + s[1].abs() > 0.0, "intro shake");
        fx.t = 0.25;
        assert!(fx.cover() > 0.99, "plate hides person from the start: {}", fx.cover());
        assert!(fx.log_alpha() > 0.99, "clones visible: {}", fx.log_alpha());
        fx.t = 1.0;
        assert_eq!(fx.shake_px(480.0), [0.0, 0.0], "no shake during the middle");
        assert_eq!(fx.flash_alpha(), 0.0);
        fx.t = 2.4;
        assert!(fx.cover() > 0.99);
        assert!(fx.log_alpha() > 0.99);
        fx.t = 2.76;
        let burst_shake = fx.shake_px(480.0);
        assert!(burst_shake[0].abs() + burst_shake[1].abs() > 0.0, "burst shake");
        assert!(fx.flash_alpha() > 0.1, "burst flash");
        fx.t = 3.2;
        assert!(fx.cover() < 0.5, "plate hands back to the live frame: {}", fx.cover());
        assert_eq!(fx.log_alpha(), 0.0, "clones are gone by the burst");
        fx.t = 3.5;
        assert_eq!(fx.cover(), 0.0);
        assert_eq!(fx.flash_alpha(), 0.0);
        assert_eq!(fx.shake_px(480.0), [0.0, 0.0]);
    }

    #[test]
    fn compose_clones_fills_the_frame_then_bursts_and_restores_live() {
        let (w, h) = (320usize, 240usize);
        let (live, plate, mask) = scene(w, h);
        let mut fx = KawarimiEffect::new();
        fx.trigger_clones(&mask, 42);
        let mut comp = Compositor::new();

        // Staged frames.
        let f_early = render_at(&mut comp, &live, &plate, &mask, &mut fx, 0.05);
        let f_mid = render_at(&mut comp, &live, &plate, &mask, &mut fx, 0.9);
        let f_full = render_at(&mut comp, &live, &plate, &mask, &mut fx, 2.4);
        let f_burst = render_at(&mut comp, &live, &plate, &mask, &mut fx, 2.95);
        let f_end = render_at(&mut comp, &live, &plate, &mask, &mut fx, 3.5);

        for (name, f) in [("0.05", &f_early), ("0.9", &f_mid), ("2.4", &f_full), ("2.95", &f_burst)] {
            let d = mean_abs_diff(f, &live);
            assert!(d > 8.0, "frame at t={name} should differ clearly from live, mean diff {d}");
        }

        // Clones accumulate: distinctive person colour grows from t=0.9 to t=2.4.
        let c_mid = person_pixel_count(&f_mid);
        let c_full = person_pixel_count(&f_full);
        assert!(
            c_full > c_mid + 4000,
            "clones should fill more of the frame: t=0.9 {c_mid} px vs t=2.4 {c_full} px"
        );
        assert!(
            c_full > (w * h) / 4,
            "clones should dominate the frame at t=2.4: {c_full} / {} px",
            w * h
        );

        // At full stage most grid cells are dominated by clone cutouts.
        let mut dominated = 0;
        for gy in 0..SLOT_ROWS {
            for gx in 0..SLOT_COLS {
                let mut person = 0;
                let mut total = 0;
                for y in gy * h / SLOT_ROWS..(gy + 1) * h / SLOT_ROWS {
                    for x in gx * w / SLOT_COLS..(gx + 1) * w / SLOT_COLS {
                        total += 1;
                        if is_person_px(f_full.get(x, y)) {
                            person += 1;
                        }
                    }
                }
                if person * 10 >= total * 3 {
                    dominated += 1;
                }
            }
        }
        assert!(dominated >= 8, "clone cutouts should dominate the grid, only {dominated}/9 cells");

        // Big smoke burst: bright low-saturation smoke dominates the frame.
        let smoke = smoke_pixel_count(&f_burst);
        assert!(
            smoke > (w * h) * 55 / 100,
            "smoke should dominate the burst frame: {smoke} / {} px",
            w * h
        );

        // Near the end the live frame is back, person visible again.
        let end_diff = mean_abs_diff(&f_end, &live);
        assert!(end_diff < 2.0, "live frame should be restored near the end, mean diff {end_diff}");
        assert_eq!(f_end.get(w / 2, h / 2), [230, 90, 60], "live person visible at the end");
    }

    #[test]
    fn clone_render_is_deterministic_per_seed() {
        let (w, h) = (160usize, 120usize);
        let (live, plate, mask) = scene(w, h);
        let mut comp_a = Compositor::new();
        let mut comp_b = Compositor::new();
        let mut fx_a = KawarimiEffect::new();
        let mut fx_b = KawarimiEffect::new();
        fx_a.trigger_clones(&mask, 42);
        fx_b.trigger_clones(&mask, 42);
        for t in [0.15f32, 0.8, 1.7, 2.4, 2.85, 3.1] {
            let a = render_at(&mut comp_a, &live, &plate, &mask, &mut fx_a, t);
            let b = render_at(&mut comp_b, &live, &plate, &mask, &mut fx_b, t);
            assert_eq!(a.data, b.data, "same seed must reproduce frame at t={t}");
        }
        // Different seed shuffles clone order / variations, so an intermediate frame differs.
        let mut comp_c = Compositor::new();
        let mut fx_c = KawarimiEffect::new();
        fx_c.trigger_clones(&mask, 977);
        let a = render_at(&mut comp_a, &live, &plate, &mask, &mut fx_a, 0.9);
        let c = render_at(&mut comp_c, &live, &plate, &mask, &mut fx_c, 0.9);
        assert_ne!(a.data, c.data, "different seed should vary the clone layout / order");
    }

    #[test]
    fn compose_clones_without_mask_or_plate_still_renders() {
        let (w, h) = (160usize, 120usize);
        let (live, _, mask) = scene(w, h);
        let mut fx = KawarimiEffect::new();
        fx.trigger_clones(&mask, 3);
        let mut comp = Compositor::new();
        let mut out = RgbFrame::new(w, h);
        fx.t = 2.4;
        let input = ComposeInput {
            frame: &live,
            mask: None,
            hands: &[],
            seal: None,
            clone_seal: None,
            plate: None,
            fx: &fx,
        };
        comp.compose(&input, &mut out);
        assert!(mean_abs_diff(&out, &live) > 5.0, "fallback ellipse clones still draw over the frame");
        // Wrong-sized mask also falls back instead of panicking.
        let mut wrong = Mask::new(10, 10);
        wrong.data.fill(1.0);
        let input_wrong = ComposeInput {
            frame: &live,
            mask: Some(&wrong),
            hands: &[],
            seal: None,
            clone_seal: None,
            plate: None,
            fx: &fx,
        };
        let mut out2 = RgbFrame::new(w, h);
        comp.compose(&input_wrong, &mut out2);
        assert_eq!(out.data, out2.data, "wrong-sized mask uses the same centred ellipse fallback");
    }
}
