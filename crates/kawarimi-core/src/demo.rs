//! Deterministic demo scene: a stylized cozy room and a ninja drawn with the same raster
//! toolkit as the effects. It feeds `--demo` and the headless Rune scenes (`live`, `seal`,
//! `kawarimi`, `setup`) so the app can be inspected without a webcam.

use crate::draw::{Canvas, mix_rgb, noise2};
use crate::frame::{Mask, RgbFrame, smoothstep};
use crate::hand::{Hand, Landmark, NUM_LANDMARKS};

pub const DEMO_W: usize = 640;
pub const DEMO_H: usize = 480;

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

pub struct DemoKit {
    pub plate: RgbFrame,
    ninja: Canvas,
}

impl DemoKit {
    pub fn new() -> Self {
        let plate = paint_room();
        let mut ninja = Canvas::new(DEMO_W, DEMO_H);
        paint_ninja(&mut ninja);
        Self { plate, ninja }
    }

    /// Frame with the ninja (and an optional foreground hand) plus the person matte.
    pub fn frame(&self, hand: Option<&Hand>) -> (RgbFrame, Mask) {
        let mut layer = self.ninja.clone();
        if let Some(h) = hand {
            paint_hand_silhouette(&mut layer, h);
        }
        let mut frame = self.plate.clone();
        // Ground shadow under the ninja (not part of the person matte).
        let mut shadow = Canvas::new(DEMO_W, DEMO_H);
        shadow.ellipse(320.0, 462.0, 104.0, 19.0, 0.0, [0.0, 0.0, 0.0], 0.22);
        shadow.ellipse(320.0, 462.0, 76.0, 12.0, 0.0, [0.0, 0.0, 0.0], 0.22);
        shadow.composite_over(&mut frame, 1.0);
        layer.composite_over(&mut frame, 1.0);
        let mut mask = Mask::new(DEMO_W, DEMO_H);
        for (i, p) in layer.px.iter().enumerate() {
            mask.data[i] = p[3].clamp(0.0, 1.0);
        }
        // Slight blur so the matte behaves like a segmentation network's soft matte.
        let mask = mask.box_blur(1);
        (frame, mask)
    }
}

impl Default for DemoKit {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------------------------
// Room
// ---------------------------------------------------------------------------------------------

fn paint_room() -> RgbFrame {
    let mut c = Canvas::new(DEMO_W, DEMO_H);
    let w = DEMO_W;
    let h = DEMO_H;

    // Wall: warm dusk plaster, brighter near the shoji window light.
    for y in 0..h {
        for x in 0..w {
            let fy = y as f32;
            let fx = x as f32;
            let floor_y = 346.0;
            if fy < floor_y {
                let t = (fy / floor_y).clamp(0.0, 1.0);
                let mut col = [0.0f32; 3];
                // vertical gradient: peach wall to deeper terracotta
                let top = rgb(226, 166, 119);
                let bot = rgb(172, 108, 78);
                for k in 0..3 {
                    col[k] = top[k] + (bot[k] - top[k]) * t;
                }
                // warm glow from the window (left side)
                let dx = (fx - 150.0) / 330.0;
                let dy = (fy - 175.0) / 260.0;
                let glow = (-(dx * dx + dy * dy) * 2.4).exp();
                col = mix_rgb(col, rgb(255, 214, 150), glow * 0.30);
                // darker toward the right wall corner
                let dark = smoothstep(420.0, 660.0, fx) * 0.16 + t * 0.08;
                col = mix_rgb(col, rgb(96, 58, 48), dark);
                // plaster texture
                let n = noise2(fx * 0.035, fy * 0.035) * 0.5 + noise2(fx * 0.11, fy * 0.09) * 0.5;
                let tex = (n - 0.5) * 0.045;
                for k in 0..3 {
                    col[k] = (col[k] + tex).clamp(0.0, 1.0);
                }
                c.blend(x, y, col, 1.0);
            } else {
                // Wooden floor in perspective.
                let t = ((fy - floor_y) / (h as f32 - floor_y)).clamp(0.0, 1.0);
                let mut col = mix_rgb(rgb(112, 70, 40), rgb(68, 41, 22), t);
                // plank seams converging toward the horizon center.
                let depth = 0.35 + 0.65 * t;
                let vx = (fx - 320.0) / (90.0 * depth);
                let seam_v = (vx - vx.round()).abs();
                if seam_v < 0.035 / depth.max(0.4) {
                    col = mix_rgb(col, rgb(38, 22, 12), 0.55);
                }
                // horizontal plank ends
                let rows = [0.30f32, 0.62, 0.86];
                for r in rows {
                    if (t - r).abs() < 0.012 {
                        col = mix_rgb(col, rgb(38, 22, 12), 0.5);
                    }
                }
                // grain
                let g = (noise2(fx * 0.02, fy * 0.35) - 0.5) * 0.06;
                for k in 0..3 {
                    col[k] = (col[k] + g).clamp(0.0, 1.0);
                }
                // shadow near the wall base
                let shadow = (1.0 - smoothstep(0.0, 0.12, t)) * 0.45;
                col = mix_rgb(col, rgb(28, 16, 10), shadow);
                c.blend(x, y, col, 1.0);
            }
        }
    }

    // Baseboard.
    c.rounded_rect(0.0, 336.0, 640.0, 13.0, 0.0, rgb(52, 32, 18), 1.0);
    c.rounded_rect(0.0, 336.0, 640.0, 3.0, 0.0, rgb(112, 74, 44), 0.85);

    // --- Shoji window on the left wall --------------------------------------------------------
    let (wx0, wy0, wx1, wy1) = (42.0f32, 56.0, 250.0, 302.0);
    // Halo glow around the window.
    for p in [1.0f32, 0.7, 0.45] {
        let m = 34.0 * p;
        c.rounded_rect(wx0 - m, wy0 - m, (wx1 - wx0) + 2.0 * m, (wy1 - wy0) + 2.0 * m, 16.0, rgb(255, 210, 140), 0.055);
    }
    // Paper gradient with inner sun glow.
    for y in wy0 as usize..wy1 as usize {
        for x in wx0 as usize..wx1 as usize {
            let fy = y as f32;
            let fx = x as f32;
            let ty = (fy - wy0) / (wy1 - wy0);
            let base = mix_rgb(rgb(255, 233, 186), rgb(255, 192, 122), ty);
            let dx = (fx - 136.0) / 150.0;
            let dy = (fy - 130.0) / 150.0;
            let sun = (-(dx * dx + dy * dy) * 1.8).exp();
            let col = mix_rgb(base, rgb(255, 246, 214), sun * 0.55);
            c.blend(x, y, col, 1.0);
        }
    }
    // Bamboo silhouette on the paper (bottom right pane).
    let bamboo = rgb(84, 92, 52);
    c.line(214.0, 296.0, 206.0, 214.0, 3.0, bamboo, 0.55);
    c.line(206.0, 250.0, 190.0, 236.0, 2.2, bamboo, 0.5);
    c.ellipse(188.0, 234.0, 13.0, 3.6, -0.6, bamboo, 0.55);
    c.ellipse(200.0, 226.0, 12.0, 3.4, -0.35, bamboo, 0.5);
    c.ellipse(222.0, 228.0, 12.0, 3.4, 0.42, bamboo, 0.5);
    c.ellipse(180.0, 244.0, 11.0, 3.2, -0.9, bamboo, 0.45);
    // Frame and mullions.
    let wood = rgb(58, 36, 20);
    let wood_hi = rgb(104, 68, 38);
    // Outer wooden frame.
    c.rounded_rect(wx0 - 9.0, wy0 - 9.0, wx1 - wx0 + 18.0, wy1 - wy0 + 18.0, 4.0, wood, 1.0);
    // Re-paint the paper area slightly inset (over the frame fill).
    for y in wy0 as usize..wy1 as usize {
        for x in wx0 as usize..wx1 as usize {
            let fy = y as f32;
            let fx = x as f32;
            let ty = (fy - wy0) / (wy1 - wy0);
            let base = mix_rgb(rgb(255, 233, 186), rgb(255, 192, 122), ty);
            let dx = (fx - 136.0) / 150.0;
            let dy = (fy - 130.0) / 150.0;
            let sun = (-(dx * dx + dy * dy) * 1.8).exp();
            let col = mix_rgb(base, rgb(255, 246, 214), sun * 0.55);
            c.blend(x, y, col, 1.0);
        }
    }
    // Mullion grid (3 columns x 4 rows).
    for k in 1..3 {
        let x = wx0 + (wx1 - wx0) * k as f32 / 3.0;
        c.rounded_rect(x - 3.5, wy0, 7.0, wy1 - wy0, 0.0, wood, 1.0);
        c.rounded_rect(x - 3.5, wy0, 2.0, wy1 - wy0, 0.0, wood_hi, 0.55);
    }
    for k in 1..4 {
        let y = wy0 + (wy1 - wy0) * k as f32 / 4.0;
        c.rounded_rect(wx0, y - 3.5, wx1 - wx0, 7.0, 0.0, wood, 1.0);
        c.rounded_rect(wx0, y - 3.5, wx1 - wx0, 2.0, 0.0, wood_hi, 0.45);
    }
    // Window sill.
    c.rounded_rect(wx0 - 20.0, wy1 + 9.0, (wx1 - wx0) + 40.0, 11.0, 3.0, rgb(48, 29, 16), 1.0);
    c.rounded_rect(wx0 - 20.0, wy1 + 9.0, (wx1 - wx0) + 40.0, 3.5, 2.0, rgb(126, 84, 48), 0.9);
    // Re-draw the lower frame band over the sill seam.
    c.rounded_rect(wx0 - 9.0, wy1 - 2.0, wx1 - wx0 + 18.0, 11.0, 2.0, wood, 1.0);

    // --- Hanging scroll on the right wall -----------------------------------------------------
    let (sx0, sy0, sx1, sy1) = (486.0f32, 70.0, 566.0, 270.0);
    // soft wall shadow behind the scroll
    c.rounded_rect(sx0 + 6.0, sy0 + 8.0, sx1 - sx0, sy1 - sy0, 4.0, rgb(70, 40, 30), 0.25);
    // cord + nail
    c.circle(526.0, 58.0, 3.0, rgb(40, 28, 20), 1.0);
    c.line(526.0, 60.0, sx0 + 14.0, sy0, 2.0, rgb(48, 34, 22), 0.9);
    c.line(526.0, 60.0, sx1 - 14.0, sy0, 2.0, rgb(48, 34, 22), 0.9);
    // paper
    for y in sy0 as usize..sy1 as usize {
        for x in sx0 as usize..sx1 as usize {
            let t = (y as f32 - sy0) / (sy1 - sy0);
            let mut col = mix_rgb(rgb(244, 232, 210), rgb(224, 206, 178), t);
            let edge = ((x as f32 - sx0) / 12.0).min((sx1 - x as f32) / 12.0).clamp(0.0, 1.0);
            col = mix_rgb(rgb(196, 172, 138), col, edge);
            c.blend(x, y, col, 1.0);
        }
    }
    // top rod
    c.rounded_rect(sx0 - 8.0, sy0 - 6.0, sx1 - sx0 + 16.0, 10.0, 4.0, rgb(46, 29, 17), 1.0);
    c.rounded_rect(sx0 - 8.0, sy0 - 6.0, sx1 - sx0 + 16.0, 3.0, 2.0, rgb(118, 78, 42), 0.8);
    // enso brush circle
    let ink = rgb(34, 29, 24);
    c.arc(526.0, 146.0, 33.0, 7.5, 0.55, 4.95, ink, 0.90);
    c.arc(526.0, 146.0, 33.0, 4.0, 4.6, 5.9, ink, 0.75);
    c.circle(524.0, 117.0, 4.4, ink, 0.9);
    // red seal
    c.rounded_rect(530.0, 192.0, 19.0, 19.0, 2.5, rgb(168, 52, 40), 0.95);
    c.line(535.0, 197.0, 544.0, 206.0, 2.2, rgb(246, 232, 210), 0.85);
    c.line(544.0, 197.0, 536.0, 206.0, 2.2, rgb(246, 232, 210), 0.85);
    // bottom rod
    c.rounded_rect(sx0 - 8.0, sy1 - 4.0, sx1 - sx0 + 16.0, 11.0, 4.0, rgb(42, 26, 15), 1.0);
    c.rounded_rect(sx0 - 8.0, sy1 - 4.0, sx1 - sx0 + 16.0, 3.0, 2.0, rgb(108, 70, 38), 0.8);

    // --- Potted plant bottom right ------------------------------------------------------------
    let leaf = |c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, col: [f32; 3]| {
        c.ellipse(cx, cy, rx + 3.0, ry + 3.0, rot, rgb(16, 40, 28), 0.85);
        c.ellipse(cx, cy, rx, ry, rot, col, 1.0);
        let (s, co) = rot.sin_cos();
        let a = rx * 0.85;
        c.line(cx - co * a, cy - s * a, cx + co * a, cy + s * a, 2.0, rgb(128, 190, 132), 0.55);
    };
    let g1 = rgb(38, 92, 62);
    let g2 = rgb(52, 118, 78);
    let g3 = rgb(30, 74, 52);
    leaf(&mut c, 548.0, 342.0, 52.0, 19.0, -0.95, g3);
    leaf(&mut c, 586.0, 316.0, 54.0, 20.0, -1.32, g1);
    leaf(&mut c, 622.0, 340.0, 50.0, 19.0, -0.45, g2);
    leaf(&mut c, 566.0, 368.0, 48.0, 18.0, 1.75, g2);
    leaf(&mut c, 628.0, 384.0, 50.0, 18.0, 0.72, g3);
    leaf(&mut c, 604.0, 362.0, 46.0, 17.0, -1.72, g2);
    // stems
    c.line(584.0, 392.0, 560.0, 348.0, 4.0, rgb(26, 66, 44), 0.9);
    c.line(586.0, 392.0, 592.0, 322.0, 4.0, rgb(26, 66, 44), 0.9);
    c.line(588.0, 392.0, 620.0, 352.0, 4.0, rgb(26, 66, 44), 0.9);
    // pot
    c.rounded_rect(544.0, 386.0, 86.0, 18.0, 7.0, rgb(60, 32, 20), 1.0);
    c.rounded_rect(548.0, 390.0, 78.0, 12.0, 5.0, rgb(196, 98, 60), 1.0);
    c.rounded_rect(548.0, 390.0, 78.0, 4.0, 2.0, rgb(238, 148, 100), 0.75);
    c.rounded_rect(552.0, 402.0, 70.0, 62.0, 12.0, rgb(56, 30, 19), 1.0);
    c.rounded_rect(555.0, 403.0, 64.0, 58.0, 10.0, rgb(178, 86, 52), 1.0);
    c.rounded_rect(555.0, 403.0, 22.0, 58.0, 10.0, rgb(214, 122, 78), 0.55);
    c.rounded_rect(571.0, 414.0, 34.0, 5.0, 2.0, rgb(120, 54, 34), 0.6);

    // --- Floor cushion on the left ------------------------------------------------------------
    c.ellipse(150.0, 446.0, 86.0, 18.0, 0.0, rgb(28, 15, 10), 0.35);
    c.rounded_rect(74.0, 424.0, 152.0, 30.0, 14.0, rgb(84, 34, 30), 1.0);
    c.rounded_rect(76.0, 424.0, 148.0, 24.0, 12.0, rgb(152, 62, 52), 1.0);
    c.rounded_rect(86.0, 427.0, 100.0, 6.0, 3.0, rgb(198, 104, 86), 0.6);
    c.circle(150.0, 437.0, 5.0, rgb(214, 170, 96), 0.85);
    c.circle(150.0, 437.0, 2.2, rgb(120, 44, 36), 0.9);

    // Final grade: vignette + subtle grain.
    let mut out = RgbFrame::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let p = c.px[y * w + x];
            let a = p[3].max(1e-4);
            let mut col = [p[0] / a, p[1] / a, p[2] / a];
            let nx = (x as f32 - w as f32 * 0.5) / (w as f32 * 0.5);
            let ny = (y as f32 - h as f32 * 0.5) / (h as f32 * 0.5);
            let vig = 1.0 - 0.28 * smoothstep(0.55, 1.35, (nx * nx + ny * ny).sqrt());
            let grain = (noise2(x as f32 * 0.9 + 3.3, y as f32 * 0.9 + 8.1) - 0.5) * 0.028;
            for k in 0..3 {
                col[k] = (col[k] * vig + grain).clamp(0.0, 1.0);
            }
            out.set(x, y, [(col[0] * 255.0) as u8, (col[1] * 255.0) as u8, (col[2] * 255.0) as u8]);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Ninja
// ---------------------------------------------------------------------------------------------

fn paint_ninja(c: &mut Canvas) {
    let outline = rgb(15, 20, 34);
    let tunic = rgb(40, 54, 88);
    let tunic_dark = rgb(27, 37, 62);
    let tunic_hi = rgb(64, 82, 124);
    let skin = rgb(233, 180, 142);
    let skin_shade = rgb(202, 144, 110);
    let headband = rgb(226, 108, 44);
    let headband_dark = rgb(176, 76, 28);
    let orange = rgb(232, 124, 48);
    let orange_dark = rgb(174, 84, 28);

    // --- Legs / sandals -----------------------------------------------------------------------
    for (x0, flip) in [(280.0f32, 1.0f32), (326.0, -1.0)] {
        let _ = flip;
        c.rounded_rect(x0 - 4.0, 348.0 - 4.0, 38.0 + 8.0, 116.0 + 8.0, 16.0, outline, 1.0);
        c.rounded_rect(x0, 348.0, 38.0, 116.0, 13.0, tunic_dark, 1.0);
        c.rounded_rect(x0 + 4.0, 352.0, 9.0, 90.0, 5.0, tunic, 0.7);
        // shin wraps
        c.rounded_rect(x0 + 1.0, 424.0, 36.0, 30.0, 7.0, rgb(206, 198, 178), 1.0);
        c.line(x0 + 3.0, 434.0, x0 + 35.0, 428.0, 2.4, rgb(150, 140, 122), 0.8);
        c.line(x0 + 3.0, 446.0, x0 + 35.0, 440.0, 2.4, rgb(150, 140, 122), 0.8);
        // sandal
        c.rounded_rect(x0 - 5.0, 452.0, 48.0, 18.0, 8.0, rgb(58, 38, 24), 1.0);
        c.rounded_rect(x0 - 2.0, 452.0, 42.0, 7.0, 4.0, rgb(104, 72, 44), 0.85);
    }

    // --- Arms (behind torso outline, hanging at the sides) -----------------------------------
    let arm = |c: &mut Canvas, ax: f32, ay: f32, bx: f32, by: f32, hand: [f32; 2]| {
        c.line(ax, ay, bx, by, 36.0, outline, 1.0);
        c.line(ax, ay, bx, by, 28.0, tunic, 1.0);
        c.line(ax - 2.0, ay + 4.0, bx - 2.0, by - 4.0, 7.0, tunic_hi, 0.45);
        // wrist wrap
        c.circle(bx, by, 16.0, outline, 1.0);
        c.circle(bx, by, 12.5, rgb(204, 196, 176), 1.0);
        // hand
        c.circle(hand[0], hand[1], 15.0, outline, 1.0);
        c.circle(hand[0], hand[1], 12.0, skin, 1.0);
        c.ellipse(hand[0] + 4.0, hand[1] + 3.0, 6.0, 8.0, 0.2, skin_shade, 0.6);
    };
    arm(c, 282.0, 232.0, 258.0, 316.0, [252.0, 336.0]);
    arm(c, 358.0, 232.0, 382.0, 312.0, [388.0, 332.0]);

    // --- Torso -------------------------------------------------------------------------------
    c.rounded_rect(264.0, 210.0, 112.0, 152.0, 30.0, outline, 1.0);
    c.rounded_rect(268.0, 214.0, 104.0, 146.0, 27.0, tunic, 1.0);
    // vertical shading: lighter left
    for y in 218..356 {
        for x in 272..368 {
            let u = (x as f32 - 272.0) / 96.0;
            let v = (y as f32 - 218.0) / 138.0;
            let base = mix_rgb(tunic, tunic_dark, smoothstep(0.15, 0.95, u * 0.75 + v * 0.35));
            let lit = (-((u - 0.24) / 0.22).powi(2)).exp() * (1.0 - v * 0.55) * 0.38;
            let col = mix_rgb(base, tunic_hi, lit);
            // keep inside the rounded torso silhouette
            let dx = (x as f32 - 320.0).abs();
            let edge = 52.0 - 27.0 * (1.0 - smoothstep(27.0, 0.0, (y as f32 - 214.0).min(360.0 - y as f32)).max(0.0));
            if dx < edge - 1.0 {
                c.blend(x, y, col, 1.0);
            }
        }
    }
    // collar V
    c.ellipse(320.0, 214.0, 24.0, 16.0, 0.0, outline, 1.0);
    c.ellipse(320.0, 216.0, 19.0, 12.0, 0.0, rgb(226, 214, 192), 1.0);
    c.line(320.0, 224.0, 320.0, 252.0, 3.0, tunic_dark, 0.9);
    // vest seams
    c.line(292.0, 232.0, 286.0, 326.0, 2.5, tunic_dark, 0.7);
    c.line(348.0, 232.0, 354.0, 326.0, 2.5, tunic_dark, 0.7);
    // belt / sash
    c.rounded_rect(262.0, 326.0, 116.0, 28.0, 9.0, outline, 1.0);
    c.rounded_rect(266.0, 329.0, 108.0, 22.0, 7.0, orange, 1.0);
    c.rounded_rect(266.0, 329.0, 108.0, 8.0, 5.0, rgb(255, 168, 92), 0.55);
    c.rounded_rect(270.0, 342.0, 100.0, 7.0, 3.0, orange_dark, 0.75);
    // knot + tails
    c.circle(282.0, 342.0, 11.0, outline, 1.0);
    c.circle(282.0, 342.0, 8.0, orange, 1.0);
    c.rounded_rect(268.0, 348.0, 13.0, 46.0, 6.0, outline, 1.0);
    c.rounded_rect(270.0, 350.0, 9.0, 42.0, 4.0, orange_dark, 1.0);
    c.rounded_rect(286.0, 348.0, 12.0, 38.0, 6.0, outline, 1.0);
    c.rounded_rect(288.0, 350.0, 8.0, 34.0, 4.0, orange, 1.0);
    // pouch on the right hip
    c.rounded_rect(340.0, 348.0, 26.0, 24.0, 6.0, outline, 1.0);
    c.rounded_rect(343.0, 350.0, 20.0, 19.0, 4.0, rgb(74, 54, 38), 1.0);
    c.circle(353.0, 356.0, 2.4, rgb(214, 178, 96), 0.9);

    // --- Head ---------------------------------------------------------------------------------
    // hood
    c.circle(320.0, 176.0, 53.0, outline, 1.0);
    c.circle(320.0, 176.0, 49.0, tunic, 1.0);
    c.ellipse(302.0, 150.0, 26.0, 15.0, -0.55, tunic_hi, 0.55);
    // face opening
    c.rounded_rect(283.0, 152.0, 74.0, 58.0, 23.0, outline, 1.0);
    c.rounded_rect(286.5, 155.5, 67.0, 51.0, 20.0, skin, 1.0);
    c.rounded_rect(322.0, 160.0, 29.0, 43.0, 16.0, skin_shade, 0.42);
    // eyes (focused)
    c.ellipse(302.0, 182.0, 5.6, 6.6, 0.0, rgb(28, 26, 32), 1.0);
    c.ellipse(338.0, 182.0, 5.6, 6.6, 0.0, rgb(28, 26, 32), 1.0);
    c.circle(300.6, 180.2, 1.8, [1.0, 0.98, 0.94], 0.95);
    c.circle(336.6, 180.2, 1.8, [1.0, 0.98, 0.94], 0.95);
    // brows (slightly angled, determined)
    c.line(293.0, 171.5, 311.0, 174.5, 3.6, rgb(38, 27, 22), 0.95);
    c.line(347.0, 171.5, 329.0, 174.5, 3.6, rgb(38, 27, 22), 0.95);
    // nose + mouth
    c.line(320.0, 187.0, 318.0, 194.0, 2.6, rgb(186, 124, 96), 0.8);
    c.line(314.0, 201.5, 325.0, 202.5, 2.8, rgb(140, 74, 62), 0.9);
    // cheek marks (ninja face paint)
    c.line(295.0, 194.0, 306.0, 197.0, 2.2, rgb(186, 124, 96), 0.65);
    c.line(345.0, 194.0, 334.0, 197.0, 2.2, rgb(186, 124, 96), 0.65);

    // headband
    c.rounded_rect(268.0, 148.0, 104.0, 21.0, 9.0, outline, 1.0);
    c.rounded_rect(271.5, 150.5, 97.0, 16.0, 7.0, headband, 1.0);
    c.rounded_rect(272.0, 150.5, 96.0, 5.5, 3.0, rgb(255, 160, 96), 0.5);
    c.rounded_rect(272.0, 161.5, 96.0, 5.0, 2.5, headband_dark, 0.65);
    // metal plate
    c.rounded_rect(296.0, 149.0, 48.0, 21.0, 6.0, rgb(72, 80, 90), 1.0);
    c.rounded_rect(298.0, 151.0, 44.0, 17.0, 5.0, rgb(200, 208, 214), 1.0);
    c.rounded_rect(299.0, 152.0, 42.0, 6.0, 3.0, rgb(240, 244, 246), 0.6);
    // leaf swirl mark
    c.arc(320.0, 159.5, 5.2, 2.6, -0.4, 4.4, rgb(58, 70, 82), 0.95);
    c.line(318.0, 164.6, 313.0, 165.8, 2.4, rgb(58, 70, 82), 0.95);
    c.circle(303.0, 159.5, 1.4, rgb(96, 104, 112), 0.9);
    c.circle(337.0, 159.5, 1.4, rgb(96, 104, 112), 0.9);
    // headband tails fluttering to the left
    c.ellipse(258.0, 156.0, 22.0, 7.5, -0.25, outline, 1.0);
    c.ellipse(258.0, 156.0, 19.0, 5.2, -0.25, headband, 1.0);
    c.ellipse(250.0, 172.0, 26.0, 7.5, 0.35, outline, 1.0);
    c.ellipse(250.0, 172.0, 23.0, 5.2, 0.35, headband_dark, 1.0);
}

// ---------------------------------------------------------------------------------------------
// Demo hand: silhouette + landmarks
// ---------------------------------------------------------------------------------------------

/// Hand-local geometry in units of wrist→middle-MCP length (about 1.0), x right, y up (negative).
fn hand_template(joined: bool) -> [[f32; 3]; NUM_LANDMARKS] {
    // [x, y, 0]
    let mut p = [[0.0f32; 3]; NUM_LANDMARKS];
    // wrist
    p[0] = [0.0, 0.0, 0.0];
    // thumb (tucked across the palm)
    p[1] = [-0.34, -0.22, 0.0];
    p[2] = [-0.46, -0.40, 0.0];
    p[3] = [-0.44, -0.60, 0.0];
    p[4] = [-0.26, -0.64, 0.0];
    // knuckles
    p[5] = [-0.40, -0.96, 0.0]; // index mcp
    p[9] = [-0.12, -1.03, 0.0]; // middle mcp
    p[13] = [0.16, -0.99, 0.0]; // ring mcp
    p[17] = [0.40, -0.86, 0.0]; // pinky mcp

    let set_chain = |p: &mut [[f32; 3]; NUM_LANDMARKS], mcp: usize, pts: [(f32, f32); 3]| {
        for (k, (x, y)) in pts.iter().enumerate() {
            p[mcp + 1 + k] = [*x, *y, 0.0];
        }
    };

    if joined {
        // Index and middle extended and pressed together (tips and DIP joints close/parallel).
        set_chain(&mut p, 5, [(-0.31, -1.42), (-0.24, -1.78), (-0.18, -2.06)]);
        set_chain(&mut p, 9, [(-0.10, -1.50), (-0.08, -1.86), (-0.06, -2.14)]);
    } else {
        // Open hand: fingers fanned out.
        set_chain(&mut p, 5, [(-0.52, -1.42), (-0.62, -1.76), (-0.70, -2.04)]);
        set_chain(&mut p, 9, [(-0.14, -1.52), (-0.16, -1.90), (-0.18, -2.20)]);
        set_chain(&mut p, 13, [(0.14, -1.46), (0.18, -1.82), (0.21, -2.10)]);
        set_chain(&mut p, 17, [(0.50, -1.28), (0.62, -1.56), (0.72, -1.80)]);
        return p;
    }
    // Ring and pinky curled (PIP above the knuckle, tip folded back toward the palm).
    set_chain(&mut p, 13, [(0.185, -1.14), (0.165, -0.84), (0.20, -0.70)]);
    set_chain(&mut p, 17, [(0.425, -0.99), (0.415, -0.74), (0.445, -0.62)]);
    p
}

/// Build a `Hand` in frame-normalized coordinates from local template geometry.
fn hand_from_template(template: &[[f32; 3]; NUM_LANDMARKS], palm_center_px: [f32; 2], palm_px: f32, w: f32, h: f32, handedness: f32) -> Hand {
    // Local point corresponding to the palm center: midpoint between middle MCP and wrist.
    let anchor = [template[9][0] * 0.55, template[9][1] * 0.72];
    let mut landmarks = [Landmark::default(); NUM_LANDMARKS];
    for i in 0..NUM_LANDMARKS {
        let px = palm_center_px[0] + (template[i][0] - anchor[0]) * palm_px;
        let py = palm_center_px[1] + (template[i][1] - anchor[1]) * palm_px;
        landmarks[i] = Landmark { x: px / w, y: py / h, z: template[i][2] * palm_px / w };
    }
    Hand { landmarks, world: [Landmark::default(); NUM_LANDMARKS], score: 0.995, handedness }
}

/// Synthetic foreground hand at the demo resolution: `joined = true` is the two-finger seal,
/// `false` is an open hand.
pub fn demo_hand(joined: bool) -> Hand {
    let template = hand_template(joined);
    if joined {
        hand_from_template(&template, [452.0, 252.0], 88.0, DEMO_W as f32, DEMO_H as f32, 0.93)
    } else {
        hand_from_template(&template, [474.0, 262.0], 80.0, DEMO_W as f32, DEMO_H as f32, 0.93)
    }
}

/// Draw a flat-illustration hand silhouette aligned to `hand`'s landmarks so the demo camera
/// "sees" the hand that the skeleton overlay traces.
fn paint_hand_silhouette(c: &mut Canvas, hand: &Hand) {
    let w = c.w as f32;
    let h = c.h as f32;
    let p = |i: usize| -> (f32, f32) { (hand.landmarks[i].x * w, hand.landmarks[i].y * h) };
    let (wx, wy) = p(0);
    let (mx, my) = p(9);
    let palm_px = ((mx - wx).powi(2) + (my - wy).powi(2)).sqrt().max(8.0);
    let outline = rgb(34, 22, 18);
    let skin = rgb(238, 188, 148);
    let skin_shade = rgb(206, 142, 110);
    let skin_hi = rgb(252, 214, 178);

    // Joint positions for the arm/wrist stub below the hand.
    let wrist_dir = [(wx - mx) / palm_px, (wy - my) / palm_px];
    let arm_end = (wx + wrist_dir[0] * palm_px * 0.75, wy + wrist_dir[1] * palm_px * 0.75);

    let chain_capsules = |c: &mut Canvas, idxs: &[usize], width: f32, col: [f32; 3], grow: f32| {
        for wnd in idxs.windows(2) {
            let a = p(wnd[0]);
            let b = p(wnd[1]);
            c.line(a.0, a.1, b.0, b.1, width + grow, col, 1.0);
        }
        for &i in idxs {
            let q = p(i);
            c.circle(q.0, q.1, width * 0.5 + grow * 0.5, col, 1.0);
        }
    };

    // Outline pass: arm, palm, all fingers.
    let arm_w = palm_px * 0.62;
    c.line(wx, wy, arm_end.0, arm_end.1, arm_w + 7.0, outline, 1.0);
    // palm outline: chain through wrist -> thumb CMC -> knuckles -> wrist.
    let palm_chain = [0usize, 5, 9, 13, 17];
    for wnd in palm_chain.windows(2) {
        let a = p(wnd[0]);
        let b = p(wnd[1]);
        c.line(a.0, a.1, b.0, b.1, palm_px * 0.58 + 7.0, outline, 1.0);
    }
    c.circle(wx, wy, palm_px * 0.40 + 3.5, outline, 1.0);
    for i in [5usize, 9, 13, 17] {
        let q = p(i);
        c.circle(q.0, q.1, palm_px * 0.245 + 4.0, outline, 1.0);
    }
    let fingers: [(&[usize], f32); 5] = [
        (&[1, 2, 3, 4], 0.30),
        (&[5, 6, 7, 8], 0.235),
        (&[9, 10, 11, 12], 0.245),
        (&[13, 14, 15, 16], 0.225),
        (&[17, 18, 19, 20], 0.205),
    ];
    for (chain, ratio) in fingers {
        chain_capsules(c, chain, ratio * palm_px, outline, 7.0);
    }

    // Fill pass.
    c.line(wx, wy, arm_end.0, arm_end.1, arm_w, skin_shade, 1.0);
    for wnd in palm_chain.windows(2) {
        let a = p(wnd[0]);
        let b = p(wnd[1]);
        c.line(a.0, a.1, b.0, b.1, palm_px * 0.58, skin, 1.0);
    }
    c.circle(wx, wy, palm_px * 0.40, skin, 1.0);
    for i in [5usize, 9, 13, 17] {
        let q = p(i);
        c.circle(q.0, q.1, palm_px * 0.245, skin, 1.0);
    }
    // Shade the right side of the palm.
    c.ellipse(mx + palm_px * 0.16, my + palm_px * 0.20, palm_px * 0.24, palm_px * 0.34, 0.2, skin_shade, 0.35);
    for (chain, ratio) in fingers {
        // Shade first, then the lighter top highlight.
        chain_capsules(c, chain, ratio * palm_px, skin, 0.0);
    }
    // Finger highlight along the left edge and nails on fingertips.
    for (chain, ratio) in fingers {
        let a = p(chain[0]);
        let b = p(chain[chain.len() - 1]);
        c.line(a.0 - ratio * palm_px * 0.16, a.1, b.0 - ratio * palm_px * 0.16, b.1, ratio * palm_px * 0.26, skin_hi, 0.42);
        let t = p(chain[chain.len() - 1]);
        c.ellipse(t.0 + palm_px * 0.01, t.1 + palm_px * 0.02, ratio * palm_px * 0.26, ratio * palm_px * 0.34, 0.0, rgb(250, 220, 198), 0.75);
    }
    // Subtle palm crease lines.
    let c5 = p(5);
    let c17 = p(17);
    c.line(c5.0 + palm_px * 0.12, c5.1 + palm_px * 0.22, c17.0 - palm_px * 0.10, c17.1 + palm_px * 0.06, 2.2, skin_shade, 0.55);
    let c1 = p(1);
    c.line(c1.0, c1.1, mx - palm_px * 0.05, my + palm_px * 0.18, 2.2, skin_shade, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::seal_features;

    #[test]
    fn demo_seal_hand_scores_as_a_seal_and_open_hand_does_not() {
        let w = DEMO_W as f32;
        let h = DEMO_H as f32;
        let aspect = w / h;
        let seal = demo_hand(true);
        let f = seal_features(&seal, aspect);
        assert!(f.score > 0.85, "demo seal hand score {f:?}");
        let open = demo_hand(false);
        let f2 = seal_features(&open, aspect);
        assert!(f2.score < 0.15, "open demo hand should not seal: {f2:?}");
    }

    #[test]
    fn demo_frame_has_room_plate_person_frame_and_matte() {
        let kit = DemoKit::new();
        let (frame, mask) = kit.frame(Some(&demo_hand(true)));
        assert_eq!(frame.width, DEMO_W);
        assert_eq!(frame.height, DEMO_H);
        // Matte covers a plausible person-sized area.
        let cov = mask.coverage(0.5);
        assert!(cov > 0.10 && cov < 0.45, "person coverage {cov}");
        let bb = mask.bbox(0.5).expect("person bbox");
        assert!(bb.x0 < 280.0 && bb.x1 > 360.0, "person should be centered: {bb:?}");
        // Frame differs from the plate where the person stands.
        let plate_px = kit.plate.get(320, 280);
        let frame_px = frame.get(320, 280);
        assert_ne!(plate_px, frame_px);
        // And matches the plate in the top-left corner.
        assert_eq!(kit.plate.get(4, 4), frame.get(4, 4));
    }
}
