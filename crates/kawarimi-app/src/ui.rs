//! Rune view: a fixed 1200x760 studio window with the live camera stage on the left and the
//! effect / background-plate / controls sidebar on the right.

use std::sync::atomic::Ordering;

use kawarimi_core::engine::Sensitivity;
use rune::tok::motion;
use rune::{
    canvas, col, el, row, text, Color, Cx, El, Family, Gradient, LineCap, Shape, SurfaceFit,
    TextStyle,
};

use crate::state::{SceneKind, State};

// Fixed layout geometry (window 1200x760).
pub const WIN_W: f32 = 1200.0;
pub const WIN_H: f32 = 760.0;
const PAD: f32 = 20.0;
const GAP: f32 = 18.0;
const SIDEBAR_W: f32 = 336.0;
const METRICS_H: f32 = 64.0;
const STAGE_W: f32 = WIN_W - PAD * 2.0 - SIDEBAR_W - GAP; // 806
const STAGE_H: f32 = WIN_H - PAD * 2.0 - METRICS_H - 12.0; // 644

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}
const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

const BG: Color = rgb(9, 11, 16);
const PANEL: Color = rgb(16, 20, 28);
const PANEL_2: Color = rgb(22, 27, 37);
const BORDER: Color = rgb(35, 43, 58);
const TEXT: Color = rgb(244, 241, 235);
const MUTED: Color = rgb(148, 159, 178);
const FAINT: Color = rgb(94, 106, 126);
const AMBER: Color = rgb(255, 178, 36);
const ORANGE: Color = rgb(255, 122, 46);
const GREEN: Color = rgb(88, 214, 141);
const RED: Color = rgb(255, 92, 92);
const INK: Color = rgb(26, 17, 6);

// ---------------------------------------------------------------------------------------------
// Typography helpers
// ---------------------------------------------------------------------------------------------

fn display(size: f32, weight: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Inter Display")).tracking(tracking)
}

fn body(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn mono(size: f32, weight: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).mono().tracking(tracking)
}

fn cjk(size: f32, weight: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Noto Sans CJK JP")).tracking(tracking)
}

fn overline(label: &str, color: Color) -> El {
    text(label.to_uppercase()).font(mono(9.5, 700.0, 1.7)).color(color)
}

// ---------------------------------------------------------------------------------------------
// Icon shapes
// ---------------------------------------------------------------------------------------------

const SWIRL_ARC: &str = "M16.1 4.9 C11.8 2.5 6.2 4.2 4.6 8.8 C3.1 13.3 5.7 18.0 10.3 19.2 C14.8 20.4 19.3 17.7 20.1 13.2";
const SWIRL_LEAF: &str = "M14.9 2.4 C17.1 1.6 19.3 2.4 20.4 4.4 C18.4 5.9 16.0 5.6 14.9 2.4 Z";
const SEAL_FINGER_L: &str = "M9.1 2.2 C7.85 2.2 6.9 3.15 6.9 4.4 V13.6 C6.9 14.85 7.85 15.8 9.1 15.8 C10.35 15.8 11.3 14.85 11.3 13.6 V4.4 C11.3 3.15 10.35 2.2 9.1 2.2 Z";
const SEAL_FINGER_R: &str = "M14.9 2.2 C13.65 2.2 12.7 3.15 12.7 4.4 V13.6 C12.7 14.85 13.65 15.8 14.9 15.8 C16.15 15.8 17.1 14.85 17.1 13.6 V4.4 C17.1 3.15 16.15 2.2 14.9 2.2 Z";
const SEAL_KNUCKLES: &str = "M6.2 18.8 C8.5 21.4 15.5 21.4 17.8 18.8";
const REFRESH_ARC: &str = "M13.4 8 A5.4 5.4 0 1 1 11.8 4.2";
const REFRESH_HEAD: &str = "M12.1 1.6 L12.1 4.6 L9.1 4.6";

fn swirl_shape(color: Color) -> Shape {
    Shape::new().stroke_svg(SWIRL_ARC, 2.5, LineCap::Round, color).fill_svg(SWIRL_LEAF, color).view_box(24.0, 24.0)
}

fn seal_shape(color: Color) -> Shape {
    Shape::new()
        .fill_svg(SEAL_FINGER_L, color)
        .fill_svg(SEAL_FINGER_R, color)
        .stroke_svg(SEAL_KNUCKLES, 2.0, LineCap::Round, color)
        .view_box(24.0, 24.0)
}

fn refresh_shape(color: Color) -> Shape {
    Shape::new()
        .stroke_svg(REFRESH_ARC, 1.8, LineCap::Round, color)
        .stroke_svg(REFRESH_HEAD, 1.8, LineCap::Round, color)
        .view_box(16.0, 16.0)
}

fn logo_mark(size: f32) -> El {
    let pad = size * 0.23;
    el()
        .key("logo-mark")
        .size(size, size)
        .radius(size * 0.3)
        .linear_gradient(135f32.to_radians(), [(0.0, Color { r: 1.0, g: 0.82, b: 0.38, a: 1.0 }), (1.0, ORANGE)])
        .border(1.0, rgba(255, 255, 255, 0.22))
        .center()
        .shadow(0.0, 6.0, rgba(255, 140, 40, 0.28))
        .child(canvas(swirl_shape(INK)).key("logo-glyph").size(size - pad * 2.0, size - pad * 2.0))
}

// ---------------------------------------------------------------------------------------------
// Small components
// ---------------------------------------------------------------------------------------------

fn keycap(label: &str) -> El {
    el()
        .px(6.0)
        .h(20.0)
        .center()
        .radius(6.0)
        .fill(rgba(255, 255, 255, 0.06))
        .border(1.0, rgba(255, 255, 255, 0.13))
        .child(text(label).font(mono(9.0, 700.0, 1.0)).color(MUTED))
}

fn status_pill(label: &str, color: Color) -> El {
    row()
        .center_y()
        .gap(6.0)
        .px(9.0)
        .h(24.0)
        .radius(12.0)
        .fill(color.alpha(0.15))
        .border(1.0, color.alpha(0.35))
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(text(label).font(mono(9.0, 700.0, 1.2)).color(color))
}

fn toggle_switch(key: &str, on: bool, label: &'static str, toggle: fn(&mut State)) -> El {
    let knob = el()
        .key(format!("{key}-knob"))
        .size(16.0, 16.0)
        .radius(8.0)
        .fill(if on { INK } else { rgb(206, 214, 226) })
        .absolute(if on { 18.0 } else { 2.0 }, 2.0);
    el()
        .key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .focusable(true)
        .size(38.0, 20.0)
        .radius(10.0)
        .fill(if on { AMBER } else { rgb(46, 55, 71) })
        .border(1.0, if on { rgba(255, 220, 150, 0.5) } else { BORDER })
        .motion(motion::SNAPPY)
        .on_press(toggle)
        .child(knob)
}

fn panel_card(key: &str) -> El {
    col().key(key).w_full().padding(14.0).gap(8.0).radius(18.0).fill(PANEL).border(1.0, BORDER)
}

// ---------------------------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------------------------

pub fn view(s: &State, _cx: &mut Cx<State>) -> El {
    let root = row()
        .key("root")
        .w_full()
        .h_full()
        .padding(PAD)
        .gap(GAP)
        .fill(BG)
        .radial_gradient([0.12, 0.0], 720.0, [(0.0, rgba(255, 140, 50, 0.13)), (0.55, rgba(255, 120, 40, 0.035)), (1.0, rgba(255, 120, 40, 0.0))])
        .child(main_column(s))
        .child(sidebar(s));
    root
}

fn main_column(s: &State) -> El {
    col().key("main").w(STAGE_W).h_full().gap(12.0).child(stage(s)).child(metrics_bar(s))
}

fn stage(s: &State) -> El {
    let mut stage = el()
        .key("stage")
        .w(STAGE_W)
        .h(STAGE_H)
        .radius(22.0)
        .fill(PANEL)
        .border(1.0, BORDER)
        .clip_rounded(22.0);

    // The live feed fills the stage.
    stage = stage.child(
        el()
            .key("feed")
            .absolute(0.0, 0.0)
            .size(STAGE_W, STAGE_H)
            .native_surface(&s.surface, SurfaceFit::Fill),
    );

    let hud = &s.hud;

    // Top chips row (over the video).
    let live_label = if hud.demo { "DEMO FEED" } else { "LIVE CAM" };
    let live_color = if hud.demo { AMBER } else { RED };
    let mut top = row().key("top-chips").absolute(0.0, 0.0).w_full().px(16.0).py(14.0).center_y();
    top = top.child(
        row()
            .center_y()
            .gap(7.0)
            .px(11.0)
            .h(30.0)
            .radius(15.0)
            .fill(rgba(8, 10, 15, 0.66))
            .border(1.0, rgba(255, 255, 255, 0.12))
            .backdrop_blur(14.0)
            .child(el().size(7.0, 7.0).radius(3.5).fill(live_color))
            .child(text(live_label).font(mono(10.0, 700.0, 1.5)).color(TEXT)),
    );
    top = top.child(el().grow(1.0));
    // Right chips: hands + camera label.
    top = top.child(
        row()
            .center_y()
            .gap(6.0)
            .px(10.0)
            .h(30.0)
            .radius(15.0)
            .fill(rgba(8, 10, 15, 0.66))
            .border(1.0, rgba(255, 255, 255, 0.12))
            .backdrop_blur(14.0)
            .child(text(format!("{} HAND{}", hud.hands, if hud.hands == 1 { "" } else { "S" })).font(mono(10.0, 700.0, 1.3)).color(if hud.hands > 0 { TEXT } else { MUTED }))
            .child(el().size(3.0, 3.0).radius(1.5).fill(FAINT))
            .child(text(format!("{} · {:.0} FPS", hud.camera_label, hud.fps.max(0.0))).font(mono(10.0, 600.0, 1.1)).color(MUTED)),
    );
    stage = stage.child(top);

    // Bottom-left gesture hint (hidden while the effect is casting).
    if !hud.effect_active && !hud.sealing && hud.cam_error.is_none() {
        let hint_color = TEXT;
        let hint = row()
            .key("hint")
            .absolute(18.0, STAGE_H - 18.0 - 58.0)
            .h(58.0)
            .center_y()
            .gap(11.0)
            .pl(10.0)
            .pr(16.0)
            .radius(16.0)
            .fill(rgba(8, 10, 15, 0.70))
            .border(1.0, if hud.sealing { AMBER.alpha(0.55) } else { rgba(255, 255, 255, 0.12) })
            .backdrop_blur(16.0)
            .child(
                el()
                    .size(36.0, 36.0)
                    .radius(11.0)
                    .fill(if hud.sealing { AMBER.alpha(0.22) } else { rgba(255, 178, 36, 0.14) })
                    .border(1.0, AMBER.alpha(0.35))
                    .center()
                    .child(canvas(seal_shape(AMBER)).key("hint-seal-icon").size(20.0, 20.0)),
            )
            .child(
                col().gap(2.0).child(overline("Hand seal · kawarimi", AMBER)).child(
                    text("Press index + middle fingers together, curl ring + pinky · hold 0.35s").font(body(12.5, 500.0)).color(hint_color),
                ),
            );
        stage = stage.child(hint);
    }

    // Seal progress meter (bottom-right) while a seal is being held.
    if hud.sealing && !hud.effect_active && hud.cam_error.is_none() {
        let progress = hud.seal_progress.clamp(0.0, 1.0);
        let bar_w = 300.0f32;
        let pct = (progress * 100.0).round() as u32;
        let meter = col()
            .key("seal-meter")
            .absolute(STAGE_W - 18.0 - 340.0, STAGE_H - 18.0 - 72.0)
            .size(340.0, 72.0)
            .padding(14.0)
            .gap(9.0)
            .radius(16.0)
            .fill(rgba(8, 10, 15, 0.74))
            .border(1.0, AMBER.alpha(0.45))
            .backdrop_blur(16.0)
            .child(
                row().w_full().center_y().gap(8.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(AMBER))
                    .child(text(if progress >= 0.999 { "SEAL LOCKED — CASTING" } else { "SEAL RECOGNIZED — HOLD" }).font(mono(9.5, 700.0, 1.5)).color(AMBER))
                    .child(el().grow(1.0))
                    .child(text(format!("{pct}%")).font(mono(11.0, 700.0, 0.6)).color(TEXT)),
            )
            .child(
                el().key("seal-bar").w(bar_w).h(8.0).radius(4.0).fill(rgba(255, 255, 255, 0.10)).child(
                    el().key("seal-fill").h(8.0).w((bar_w * progress).max(8.0)).radius(4.0).linear_gradient(0.0, [(0.0, ORANGE), (1.0, AMBER)]),
                ),
            );
        stage = stage.child(meter);
    }

    // Center countdown overlay while recapturing the background plate.
    if let Some(t) = hud.countdown {
        let overlay = col()
            .key("countdown")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .gap(4.0)
            .fill(rgba(5, 7, 11, 0.62))
            .child(overline("Recapturing background", AMBER))
            .child(text(format!("{:.1}", t.max(0.0))).font(display(96.0, 800.0, -2.0)).color(TEXT).text_shadow(0.0, 8.0, 24.0, rgba(0, 0, 0, 0.55)))
            .child(text("Step out of frame — hold still").font(body(14.0, 550.0)).color(TEXT))
            .child(text("The first empty frame locks as the new clean plate").font(body(12.0, 450.0)).color(MUTED));
        stage = stage.child(overlay);
    }

    // "KAWARIMI!" banner while the substitution plays.
    if hud.effect_active {
        let banner = col()
            .key("banner")
            .absolute(0.0, 108.0)
            .w_full()
            .center()
            .gap(2.0)
            .child(text("変わり身の術").font(cjk(15.0, 700.0, 7.0)).color(AMBER).text_shadow(0.0, 2.0, 8.0, rgba(0, 0, 0, 0.75)))
            .child(
                text("KAWARIMI!")
                    .font(display(86.0, 900.0, -1.5))
                    .text_gradient(Gradient::linear(3.6, [(0.0, Color { r: 1.0, g: 0.86, b: 0.5, a: 1.0 }), (1.0, ORANGE)]))
                    .text_shadow(0.0, 6.0, 0.0, rgba(30, 12, 0, 0.85))
                    .text_shadow(0.0, 10.0, 28.0, rgba(0, 0, 0, 0.55)),
            )
            .child(
                el()
                    .mt(4.0)
                    .px(12.0)
                    .h(26.0)
                    .center()
                    .radius(13.0)
                    .fill(rgba(10, 8, 5, 0.72))
                    .border(1.0, AMBER.alpha(0.45))
                    .child(text("SUBSTITUTION JUTSU · TARGET REPLACED WITH LOG").font(mono(9.5, 700.0, 1.6)).color(AMBER)),
            );
        stage = stage.child(banner);
    }

    // Camera / model error card.
    if let Some(err) = &hud.cam_error {
        let msg = err.clone();
        let overlay = el().key("error-overlay").absolute(0.0, 0.0).w_full().h_full().center().fill(rgba(5, 7, 11, 0.74)).child(
            col()
                .key("error-card")
                .w(430.0)
                .padding(20.0)
                .gap(10.0)
                .radius(18.0)
                .fill(PANEL)
                .border(1.0, RED.alpha(0.45))
                .child(overline("Camera unavailable", RED))
                .child(text("Could not start the webcam").font(display(20.0, 700.0, 0.0)).color(TEXT))
                .child(text(msg).font(mono(11.0, 500.0, 0.2)).color(MUTED))
                .child(text("Check the camera cable / permissions, then retry — or launch with --demo for the animated demo feed.").font(body(12.5, 450.0)).color(MUTED).w_full().wrap())
                .child(
                    el()
                        .key("retry-camera")
                        .mt(4.0)
                        .h(38.0)
                        .px(16.0)
                        .center()
                        .radius(10.0)
                        .fill(AMBER)
                        .child(text("Retry camera").font(body(13.0, 700.0)).color(INK))
                        .on_press(|s: &mut State| {
                            s.controls.retry_camera.store(true, Ordering::Relaxed);
                        }),
                ),
        );
        stage = stage.child(overlay);
    }

    if let Some(err) = &hud.model_error {
        let msg = err.clone();
        let overlay = el().key("model-overlay").absolute(0.0, 0.0).w_full().h_full().center().fill(rgba(5, 7, 11, 0.74)).child(
            col()
                .key("model-card")
                .w(430.0)
                .padding(20.0)
                .gap(10.0)
                .radius(18.0)
                .fill(PANEL)
                .border(1.0, RED.alpha(0.45))
                .child(overline("Model error", RED))
                .child(text("On-device models did not load").font(display(20.0, 700.0, 0.0)).color(TEXT))
                .child(text(msg).font(mono(11.0, 500.0, 0.2)).color(MUTED)),
        );
        stage = stage.child(overlay);
    }

    stage
}

fn metric_cell(title: &str, value: String, sub: &str, accent: Color) -> El {
    col()
        .gap(3.0)
        .grow(1.0)
        .child(overline(title, FAINT))
        .child(
            row().center_y().gap(6.0).child(text(value).font(display(19.0, 700.0, 0.0)).color(accent)).child(text(sub.to_string()).font(body(11.0, 500.0)).color(MUTED)),
        )
}

fn divider() -> El {
    el().w(1.0).h(36.0).fill(BORDER)
}

fn metrics_bar(s: &State) -> El {
    let hud = &s.hud;
    let hands_accent = if hud.hands > 0 { TEXT } else { MUTED };
    let score = hud.seal_score.clamp(0.0, 1.0);
    let hands_cell = metric_cell("Hands", format!("{}", hud.hands), if hud.hands == 1 { "tracked" } else { "tracked" }, hands_accent);

    let score_bar_w = 74.0f32;
    let score_cell = col()
        .gap(3.0)
        .grow(1.0)
        .child(overline("Seal score", FAINT))
        .child(
            row().center_y().gap(8.0)
                .child(text(format!("{score:.2}")).font(display(19.0, 700.0, 0.0)).color(if hud.sealing { AMBER } else { TEXT }))
                .child(
                    el().w(score_bar_w).h(6.0).radius(3.0).fill(rgba(255, 255, 255, 0.09)).child(
                        el().h(6.0).w((score_bar_w * score).max(3.0)).radius(3.0).fill(if hud.sealing { AMBER } else { MUTED }),
                    ),
                ),
        );

    let perf_sub = if hud.demo {
        "demo feed".to_string()
    } else {
        format!("hands {:.1} ms · matte {:.0} ms", hud.hands_ms, hud.seg_ms)
    };
    let perf_cell = metric_cell("Pipeline", format!("{:.0} fps", hud.fps.max(0.0)), &perf_sub, TEXT);
    let source_sub = format!("{} · on-device", hud.camera_label);
    let source_cell = metric_cell("Source", hud.source.clone(), &source_sub, if hud.demo { AMBER } else { GREEN });

    row()
        .key("metrics")
        .w(STAGE_W)
        .h(METRICS_H)
        .px(20.0)
        .gap(18.0)
        .center_y()
        .radius(18.0)
        .fill(PANEL)
        .border(1.0, BORDER)
        .child(hands_cell)
        .child(divider())
        .child(score_cell)
        .child(divider())
        .child(perf_cell)
        .child(divider())
        .child(source_cell)
}

// ---------------------------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------------------------

fn sidebar(s: &State) -> El {
    col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .gap(10.0)
        .child(brand_block())
        .child(effect_card(s))
        .child(plate_card(s))
        .child(controls_card(s))
        .child(footer_row(s))
}

fn brand_block() -> El {
    row()
        .key("brand")
        .w_full()
        .gap(12.0)
        .center_y()
        .py(4.0)
        .child(logo_mark(46.0))
        .child(
            col().gap(2.0).child(
                text("KAWARIMI CAM").font(display(22.0, 800.0, 0.3)).color(TEXT),
            ).child(
                row().gap(8.0).center_y()
                    .child(text("JUTSU CAMERA EFFECTS").font(mono(9.5, 700.0, 1.8)).color(AMBER))
                    .child(el().grow(1.0))
                    .child(text("変わり身").font(cjk(12.0, 600.0, 1.5)).color(MUTED)),
            ),
        )
}

fn effect_card(s: &State) -> El {
    let hud = &s.hud;
    let (status_label, status_color) = if hud.effect_active {
        ("CASTING", AMBER)
    } else if hud.sealing {
        ("SEALING", AMBER)
    } else {
        ("ARMED", GREEN)
    };
    let log_icon = el()
        .key("log-icon")
        .size(72.0, 72.0)
        .radius(14.0)
        .fill(PANEL_2)
        .border(1.0, BORDER)
        .center()
        .child(el().key("log-pixels").size(62.0, 62.0).pixels_fit(&s.log_pixels, SurfaceFit::Fit));

    panel_card("effect-card")
        .child(
            row().w_full().center_y()
                .child(overline("Active effect", FAINT))
                .child(el().grow(1.0))
                .child(status_pill(status_label, status_color)),
        )
        .child(
            row().w_full().gap(12.0).center_y()
                .child(
                    col().gap(2.0).grow(1.0).min_w(0.0)
                        .child(row().gap(6.0).center_y().child(text("01").font(mono(10.0, 700.0, 1.2)).color(AMBER)).child(el().w(18.0).h(1.0).fill(AMBER.alpha(0.55))).child(text("変わり身の術").font(cjk(10.5, 600.0, 1.5)).color(MUTED)))
                        .child(text("Substitution Jutsu").font(display(20.0, 750.0, 0.0)).color(TEXT))
                        .child(text("Seal with two fingers and hold. Poof — you vanish and a log takes your place, leaving only the room behind.").font(body(12.0, 450.0).lh(17.0)).color(MUTED).w_full().wrap()),
                )
                .child(log_icon),
        )
        .child(
            row().w_full().center_y().gap(6.0)
                .child(text("SEAL").font(mono(8.5, 700.0, 1.4)).color(FAINT))
                .child(el().w(10.0).h(1.0).fill(BORDER))
                .child(text("HOLD 0.35s").font(mono(8.5, 700.0, 1.0)).color(FAINT))
                .child(el().w(10.0).h(1.0).fill(BORDER))
                .child(text("POOF").font(mono(8.5, 700.0, 1.4)).color(FAINT))
                .child(el().grow(1.0)),
        )
}

fn plate_card(s: &State) -> El {
    let hud = &s.hud;
    let (state_label, state_color) = if hud.countdown.is_some() {
        ("CAPTURING", AMBER)
    } else if hud.plate_locked && hud.plate_clean {
        ("LOCKED · CLEAN", GREEN)
    } else if hud.plate_locked {
        ("LOCKED · PARTIAL", AMBER)
    } else {
        ("WAITING", FAINT)
    };

    let thumb_inner: El = if s.plate_thumb_serial > 0 {
        el().key("plate-thumb").size(104.0, 78.0).pixels_fit(&s.plate_thumb, SurfaceFit::Fill)
    } else {
        col().key("plate-empty").size(104.0, 78.0).center().gap(2.0)
            .child(canvas(swirl_shape(FAINT)).size(20.0, 20.0))
            .child(text("NO PLATE").font(mono(8.0, 700.0, 1.2)).color(FAINT))
    };
    let thumb = el()
        .key("plate-thumb-box")
        .size(104.0, 78.0)
        .radius(10.0)
        .fill(PANEL_2)
        .border(1.0, BORDER)
        .clip_rounded(10.0)
        .child(thumb_inner);

    let (title, desc) = if hud.countdown.is_some() {
        ("Recapturing the room".to_string(), "Step out of frame. The first empty frame becomes the clean plate.".to_string())
    } else if hud.plate_locked && hud.plate_clean {
        ("Clean plate ready".to_string(), "The room without you. Revealed behind the log when the jutsu fires.".to_string())
    } else if hud.plate_locked {
        (
            "Partial plate locked".to_string(),
            format!(
                "{:.0}% of the room observed; the rest was reconstructed from the wall colours. Press R and step out for a pixel-perfect plate.",
                hud.plate_coverage * 100.0
            ),
        )
    } else if hud.demo {
        ("Demo plate ready".to_string(), "The animated demo feed uses the illustrated room as its clean plate.".to_string())
    } else {
        ("Waiting for a clean frame".to_string(), format!("{:.0}% collected. Press R and step out of frame so the room is captured without you.", hud.plate_coverage * 100.0))
    };
    let cov = hud.plate_coverage.clamp(0.0, 1.0);
    let cov_w = 150.0f32;
    let can_recapture = hud.cam_error.is_none();

    panel_card("plate-card")
        .child(
            row().w_full().center_y()
                .child(overline("Background plate", FAINT))
                .child(el().grow(1.0))
                .child(row().center_y().gap(5.0).child(el().size(6.0, 6.0).radius(3.0).fill(state_color)).child(text(state_label).font(mono(9.0, 700.0, 1.1)).color(state_color))),
        )
        .child(
            row().w_full().gap(12.0).center_y()
                .child(thumb)
                .child(
                    col().gap(4.0).grow(1.0).min_w(0.0)
                        .child(text(title).font(body(13.5, 650.0)).color(TEXT).w_full())
                        .child(text(desc).font(body(11.5, 450.0).lh(16.0)).color(MUTED).w_full().wrap())
                        .child(
                            row().center_y().gap(7.0).mt(2.0)
                                .child(el().w(cov_w * 0.62).h(5.0).radius(2.5).fill(rgba(255, 255, 255, 0.09)).child(el().h(5.0).w((cov_w * 0.62 * cov).max(3.0)).radius(2.5).fill(if hud.plate_clean { GREEN } else { AMBER })))
                                .child(text(format!("{:.0}%", cov * 100.0)).font(mono(9.0, 700.0, 0.6)).color(MUTED)),
                        ),
                ),
        )
        .child(
            row().w_full().gap(8.0).center_y()
                .child(
                    el()
                        .key("recapture-btn")
                        .grow(1.0)
                        .h(36.0)
                        .center_y()
                        .gap(8.0)
                        .px(12.0)
                        .radius(10.0)
                        .fill(PANEL_2)
                        .border(1.0, BORDER)
                        .opacity(if can_recapture { 1.0 } else { 0.45 })
                        .child(canvas(refresh_shape(if can_recapture { TEXT } else { FAINT })).size(14.0, 14.0))
                        .child(text(if hud.plate_locked { "Recapture background" } else { "Capture background" }).font(body(12.5, 600.0)).color(if can_recapture { TEXT } else { FAINT }))
                        .on_press(|s: &mut State| {
                            s.controls.recapture.store(true, Ordering::Relaxed);
                        }),
                )
                .child(keycap("R")),
        )
}

fn seg_button(key: &str, label: &str, selected: bool, sens: Sensitivity) -> El {
    el()
        .key(key)
        .role("radio")
        .label(label)
        .checked(selected)
        .grow(1.0)
        .h(28.0)
        .center()
        .radius(8.0)
        .fill(if selected { AMBER } else { PANEL_2 })
        .border(1.0, if selected { rgba(255, 220, 150, 0.5) } else { BORDER })
        .motion(motion::SNAPPY)
        .child(text(label).font(body(11.5, if selected { 700.0 } else { 550.0 })).color(if selected { INK } else { MUTED }))
        .on_press(move |s: &mut State| {
            s.sensitivity = sens;
            s.controls.sensitivity.store(sens.index(), Ordering::Relaxed);
        })
}

fn toggle_skeleton(s: &mut State) {
    s.show_skeleton = !s.show_skeleton;
    s.controls.show_skeleton.store(s.show_skeleton, Ordering::Relaxed);
}

fn toggle_mirror(s: &mut State) {
    s.mirror = !s.mirror;
    s.controls.mirror.store(s.mirror, Ordering::Relaxed);
}

fn controls_card(s: &State) -> El {
    let sens = s.sensitivity;
    panel_card("controls-card")
        .child(row().w_full().center_y().child(overline("Controls", FAINT)))
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).child(text("Hand skeleton").font(body(13.0, 600.0)).color(TEXT)).child(text("21 landmarks + seal ring").font(body(11.0, 450.0)).color(MUTED)))
                .child(toggle_switch("sw-skeleton", s.show_skeleton, "Show hand skeleton", toggle_skeleton)),
        )
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).child(text("Mirror camera").font(body(13.0, 600.0)).color(TEXT)).child(text("Selfie view of the feed").font(body(11.0, 450.0)).color(MUTED)))
                .child(toggle_switch("sw-mirror", s.mirror, "Mirror camera", toggle_mirror)),
        )
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).child(text("Seal sensitivity").font(body(13.0, 600.0)).color(TEXT)).child(text("How strict the gesture gate is").font(body(11.0, 450.0)).color(MUTED)))
                .child(
                    row().w(146.0).gap(4.0)
                        .child(seg_button("sens-easy", "Easy", sens == Sensitivity::Easy, Sensitivity::Easy))
                        .child(seg_button("sens-normal", "Normal", sens == Sensitivity::Normal, Sensitivity::Normal))
                        .child(seg_button("sens-strict", "Strict", sens == Sensitivity::Strict, Sensitivity::Strict)),
                ),
        )
        .child(
            row()
                .key("trigger-btn")
                .role("button")
                .label("Trigger effect")
                .focusable(true)
                .w_full()
                .h(44.0)
                .center_y()
                .gap(8.0)
                .px(16.0)
                .radius(12.0)
                .linear_gradient(0.0, [(0.0, Color { r: 1.0, g: 0.80, b: 0.36, a: 1.0 }), (1.0, ORANGE)])
                .border(1.0, rgba(255, 230, 170, 0.45))
                .shadow(0.0, 6.0, rgba(255, 130, 40, 0.25))
                .press_fill(ORANGE)
                .on_press(|s: &mut State| {
                    s.controls.trigger.store(true, Ordering::Relaxed);
                })
                .child(canvas(seal_shape(INK)).size(17.0, 17.0))
                .child(text("Trigger effect").font(body(14.0, 750.0)).color(INK))
                .child(el().grow(1.0))
                .child(keycap("SPACE")),
        )
}

fn footer_row(s: &State) -> El {
    let scene_tag = match s.scene {
        Some(SceneKind::Live) => "scene: live",
        Some(SceneKind::Seal) => "scene: seal",
        Some(SceneKind::Kawarimi) => "scene: kawarimi",
        Some(SceneKind::Setup) => "scene: setup",
        None => "v0.1.0",
    };
    row()
        .key("footer")
        .w_full()
        .px(4.0)
        .center_y()
        .child(text("MEDIAPIPE · MODNET · ORT").font(mono(8.5, 650.0, 1.0)).color(FAINT))
        .child(el().grow(1.0))
        .child(text(scene_tag).font(mono(8.5, 600.0, 1.0)).color(FAINT))
}
