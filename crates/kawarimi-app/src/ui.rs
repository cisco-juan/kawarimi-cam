//! Rune view: a fixed 1200x760 studio window with the live camera stage on the left and the
//! effect / background-plate / controls sidebar on the right.

use std::sync::atomic::Ordering;

use kawarimi_core::engine::Sensitivity;
use kawarimi_core::sprites::SubstitutionKind;
use rune::tok::motion;
use rune::{
    canvas, col, el, row, text, Color, Cx, El, Family, FileDialogOptions, Gradient, LineCap,
    ScrollSpec, Shape, SurfaceFit, TextStyle, Tx,
};

use crate::i18n;
use crate::settings::{Language, Settings};
use crate::state::{start_vcam_setup, SceneKind, State};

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
const CLONE_BACK_HEAD: &str = "M16.4 3.2 C17.7 3.2 18.7 4.3 18.7 5.6 C18.7 6.9 17.7 8 16.4 8";
const CLONE_BACK_BODY: &str = "M19.6 13.2 C21.2 14.1 22 15.8 22 17.9";
const CLONE_FRONT_HEAD: &str = "M8.8 4 C6.8 4 5.2 5.6 5.2 7.6 C5.2 9.6 6.8 11.2 8.8 11.2 C10.8 11.2 12.4 9.6 12.4 7.6 C12.4 5.6 10.8 4 8.8 4 Z";
const CLONE_FRONT_BODY: &str = "M3 20.2 C3 16.4 5.5 13.8 8.8 13.8 C12.1 13.8 14.6 16.4 14.6 20.2 C14.6 20.7 14.2 21.1 13.7 21.1 H3.9 C3.4 21.1 3 20.7 3 20.2 Z";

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

/// Twin-figure glyph for the shadow-clones effect (one filled front figure, one outlined behind).
fn clone_shape(color: Color) -> Shape {
    Shape::new()
        .stroke_svg(CLONE_BACK_HEAD, 1.6, LineCap::Round, color)
        .stroke_svg(CLONE_BACK_BODY, 1.6, LineCap::Round, color)
        .fill_svg(CLONE_FRONT_HEAD, color)
        .fill_svg(CLONE_FRONT_BODY, color)
        .view_box(24.0, 24.0)
}

fn refresh_shape(color: Color) -> Shape {
    Shape::new()
        .stroke_svg(REFRESH_ARC, 1.8, LineCap::Round, color)
        .stroke_svg(REFRESH_HEAD, 1.8, LineCap::Round, color)
        .view_box(16.0, 16.0)
}

fn settings_shape(color: Color) -> Shape {
    Shape::new()
        .stroke_svg("M3 6 H21", 1.6, LineCap::Round, color)
        .stroke_svg("M3 12 H21", 1.6, LineCap::Round, color)
        .stroke_svg("M3 18 H21", 1.6, LineCap::Round, color)
        .stroke_svg("M8 3.4 V8.6", 2.4, LineCap::Round, color)
        .stroke_svg("M15 9.4 V14.6", 2.4, LineCap::Round, color)
        .stroke_svg("M10 15.4 V20.6", 2.4, LineCap::Round, color)
        .view_box(24.0, 24.0)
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
    col().key(key).w_full().padding(10.0).gap(5.0).radius(18.0).fill(PANEL).border(1.0, BORDER)
}

fn status_pill_compact(label: &str, color: Color) -> El {
    row()
        .center_y()
        .gap(4.0)
        .px(7.0)
        .h(18.0)
        .radius(9.0)
        .fill(color.alpha(0.15))
        .border(1.0, color.alpha(0.35))
        .child(el().size(5.0, 5.0).radius(2.5).fill(color))
        .child(text(label).font(mono(8.0, 700.0, 1.0)).color(color))
}

/// Shorten a long path to `max_chars` characters with a middle ellipsis.
fn truncate_path(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars {
        return path.to_string();
    }
    let head_len = max_chars / 2;
    let tail_len = max_chars.saturating_sub(head_len + 1);
    let head: String = path.chars().take(head_len).collect();
    let tail: String = path.chars().skip(count - tail_len).collect();
    format!("{head}…{tail}")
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
    if !s.settings_open {
        return root;
    }
    el()
        .key("app-root")
        .w_full()
        .h_full()
        .fill(BG)
        .child(root)
        .child(settings_modal(s))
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
    let lang = s.settings.language;
    let strs = i18n::strings(lang);

    // Top chips row (over the video).
    let live_label = if hud.demo { strs.demo_feed_upper } else { strs.live_cam };
    let live_color = if hud.demo { AMBER } else { RED };
    let hands_label = format!("{} {}", hud.hands, if hud.hands == 1 { strs.hand_singular } else { strs.hand_plural });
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
    // Right chips: optional virtual-camera badge + hands + camera label.
    let mut right_chips = row().key("top-right-chips").center_y().gap(6.0);
    if hud.vcam_active {
        right_chips = right_chips.child(
            row()
                .key("vcam-chip")
                .center_y()
                .gap(6.0)
                .px(10.0)
                .h(30.0)
                .radius(15.0)
                .fill(GREEN.alpha(0.16))
                .border(1.0, GREEN.alpha(0.5))
                .backdrop_blur(14.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(GREEN))
                .child(text(strs.virtual_camera_chip).font(mono(10.0, 700.0, 1.5)).color(GREEN)),
        );
    }
    right_chips = right_chips.child(
        row()
            .center_y()
            .gap(6.0)
            .px(10.0)
            .h(30.0)
            .radius(15.0)
            .fill(rgba(8, 10, 15, 0.66))
            .border(1.0, rgba(255, 255, 255, 0.12))
            .backdrop_blur(14.0)
            .child(text(hands_label).font(mono(10.0, 700.0, 1.3)).color(if hud.hands > 0 { TEXT } else { MUTED }))
            .child(el().size(3.0, 3.0).radius(1.5).fill(FAINT))
            .child(text(format!("{} · {:.0} FPS", hud.camera_label, hud.fps.max(0.0))).font(mono(10.0, 600.0, 1.1)).color(MUTED)),
    );
    top = top.child(right_chips);
    stage = stage.child(top);

    // Bottom-left gesture hint: both seals, hidden while casting or holding a seal.
    if !hud.effect_active && !hud.sealing && !hud.clone_sealing && hud.cam_error.is_none() {
        let hint = row()
            .key("hint")
            .absolute(18.0, STAGE_H - 18.0 - 86.0)
            .h(86.0)
            .center_y()
            .gap(11.0)
            .pl(10.0)
            .pr(14.0)
            .radius(16.0)
            .fill(rgba(8, 10, 15, 0.70))
            .border(1.0, rgba(255, 255, 255, 0.12))
            .backdrop_blur(16.0)
            .child(
                el()
                    .size(36.0, 36.0)
                    .radius(11.0)
                    .fill(rgba(255, 178, 36, 0.14))
                    .border(1.0, AMBER.alpha(0.35))
                    .center()
                    .child(canvas(seal_shape(AMBER)).key("hint-seal-icon").size(20.0, 20.0)),
            )
            .child(
                col().gap(5.0)
                    .child(
                        col().gap(1.0)
                            .child(overline(strs.hand_seal_overline, AMBER))
                            .child(text(strs.hand_seal_hint).font(body(12.0, 500.0)).color(TEXT)),
                    )
                    .child(
                        col().gap(1.0)
                            .child(overline(strs.clone_seal_overline, AMBER))
                            .child(text(strs.clone_seal_hint).font(body(12.0, 500.0)).color(TEXT)),
                    ),
            );
        stage = stage.child(hint);
    }

    // Seal progress meter (bottom-right) while a single-hand or clone seal is being held.
    let clone_meter = hud.clone_sealing && !hud.effect_active && hud.cam_error.is_none();
    let sub_meter = hud.sealing && !hud.effect_active && hud.cam_error.is_none();
    if clone_meter {
        let progress = hud.clone_progress.clamp(0.0, 1.0);
        let bar_w = 300.0f32;
        let pct = (progress * 100.0).round() as u32;
        let seal_label = if progress >= 0.999 { strs.clone_seal_locked } else { strs.clone_seal_hold };
        let meter = col()
            .key("clone-seal-meter")
            .absolute(STAGE_W - 18.0 - 340.0, STAGE_H - 18.0 - 86.0)
            .size(340.0, 86.0)
            .padding(12.0)
            .gap(5.0)
            .radius(16.0)
            .fill(rgba(8, 10, 15, 0.74))
            .border(1.0, AMBER.alpha(0.45))
            .backdrop_blur(16.0)
            .child(
                row().w_full().center_y().gap(8.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(AMBER))
                    .child(overline(strs.clone_meter_overline, AMBER))
                    .child(el().grow(1.0))
                    .child(text(format!("{pct}%")).font(mono(11.0, 700.0, 0.6)).color(TEXT)),
            )
            .child(text(seal_label).font(mono(9.0, 700.0, 0.8)).color(AMBER))
            .child(
                el().key("clone-seal-bar").w(bar_w).h(8.0).radius(4.0).fill(rgba(255, 255, 255, 0.10)).child(
                    el().key("clone-seal-fill").h(8.0).w((bar_w * progress).max(8.0)).radius(4.0).linear_gradient(0.0, [(0.0, ORANGE), (1.0, AMBER)]),
                ),
            );
        stage = stage.child(meter);
    } else if sub_meter {
        let progress = hud.seal_progress.clamp(0.0, 1.0);
        let bar_w = 300.0f32;
        let pct = (progress * 100.0).round() as u32;
        let seal_label = if progress >= 0.999 { strs.seal_locked } else { strs.seal_hold };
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
                    .child(text(seal_label).font(mono(9.5, 700.0, 1.5)).color(AMBER))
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
            .child(overline(strs.countdown_overline, AMBER))
            .child(text(format!("{:.1}", t.max(0.0))).font(display(96.0, 800.0, -2.0)).color(TEXT).text_shadow(0.0, 8.0, 24.0, rgba(0, 0, 0, 0.55)))
            .child(text(strs.countdown_directions).font(body(14.0, 550.0)).color(TEXT))
            .child(text(strs.countdown_note).font(body(12.0, 450.0)).color(MUTED));
        stage = stage.child(overlay);
    }

    // "KAWARIMI!" / "KAGE BUNSHIN!" banner while an effect plays.
    if hud.effect_active {
        let (jp_title, main_title, banner_sub) = if hud.effect_clones {
            ("影分身の術", "KAGE BUNSHIN!", strs.clone_banner_subtitle.to_string())
        } else {
            ("変わり身の術", "KAWARIMI!", i18n::banner_subtitle(lang, s.settings.substitution_kind))
        };
        let banner = col()
            .key("banner")
            .absolute(0.0, 108.0)
            .w_full()
            .center()
            .gap(2.0)
            .child(text(jp_title).font(cjk(15.0, 700.0, 7.0)).color(AMBER).text_shadow(0.0, 2.0, 8.0, rgba(0, 0, 0, 0.75)))
            .child(
                text(main_title)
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
                    .child(
                        text(banner_sub)
                        .font(mono(9.5, 700.0, 1.6))
                        .color(AMBER),
                    ),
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
                .child(overline(strs.camera_error_overline, RED))
                .child(text(strs.camera_error_title).font(display(20.0, 700.0, 0.0)).color(TEXT))
                .child(text(msg).font(mono(11.0, 500.0, 0.2)).color(MUTED))
                .child(text(strs.camera_error_hint).font(body(12.5, 450.0)).color(MUTED).w_full().wrap())
                .child(
                    el()
                        .key("retry-camera")
                        .mt(4.0)
                        .h(38.0)
                        .px(16.0)
                        .center()
                        .radius(10.0)
                        .fill(AMBER)
                        .child(text(strs.retry_camera).font(body(13.0, 700.0)).color(INK))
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
                .child(overline(strs.model_error_overline, RED))
                .child(text(strs.model_error_title).font(display(20.0, 700.0, 0.0)).color(TEXT))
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
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let hands_accent = if hud.hands > 0 { TEXT } else { MUTED };
    let score = hud.seal_score.clamp(0.0, 1.0);
    let tracked = if hud.hands == 1 { strs.metric_tracked_singular } else { strs.metric_tracked_plural };
    let hands_cell = metric_cell(strs.metric_hands, format!("{}", hud.hands), tracked, hands_accent);

    let score_bar_w = 74.0f32;
    let score_cell = col()
        .gap(3.0)
        .grow(1.0)
        .child(overline(strs.metric_seal_score, FAINT))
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
        strs.demo_feed_lower.to_string()
    } else {
        i18n::pipeline_stats(lang, hud.hands_ms, hud.seg_ms)
    };
    let perf_cell = metric_cell(strs.metric_pipeline, format!("{:.0} fps", hud.fps.max(0.0)), &perf_sub, TEXT);
    let source_sub = i18n::source_sub(lang, &hud.camera_label);
    let source_cell = metric_cell(strs.metric_source, i18n::source_label(lang, &hud.source), &source_sub, if hud.demo { AMBER } else { GREEN });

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
        .gap(6.0)
        .child(brand_block(s))
        .child(effect_card(s))
        .child(plate_card(s))
        .child(controls_card(s))
        .child(el().grow(1.0))
        .child(settings_entry_button(s))
        .child(footer_row(s))
}

fn settings_entry_button(s: &State) -> El {
    let strs = i18n::strings(s.settings.language);
    row()
        .key("settings-open-btn")
        .role("button")
        .label(strs.open_settings_a11y)
        .focusable(true)
        .w_full()
        .h(34.0)
        .center_y()
        .gap(8.0)
        .px(12.0)
        .radius(10.0)
        .fill(PANEL)
        .border(1.0, BORDER)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| {
            s.settings_open = true;
        })
        .child(canvas(settings_shape(MUTED)).size(15.0, 15.0))
        .child(text(strs.settings_entry).font(body(12.5, 600.0)).color(TEXT))
        .child(el().grow(1.0))
        .child(keycap(","))
}

fn brand_block(s: &State) -> El {
    let strs = i18n::strings(s.settings.language);
    row()
        .key("brand")
        .w_full()
        .gap(10.0)
        .center_y()
        .py(2.0)
        .child(logo_mark(40.0))
        .child(
            col().gap(2.0).child(
                text("KAWARIMI CAM").font(display(19.0, 800.0, 0.3)).color(TEXT),
            ).child(
                row().gap(8.0).center_y()
                    .child(text(strs.brand_subtitle).font(mono(8.8, 700.0, 1.6)).color(AMBER))
                    .child(el().grow(1.0))
                    .child(text("変わり身").font(cjk(11.0, 600.0, 1.4)).color(MUTED)),
            ),
        )
}

fn effect_card(s: &State) -> El {
    let hud = &s.hud;
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let kind = s.settings.substitution_kind;
    let clone_active = hud.effect_active && hud.effect_clones;
    let sub_active = hud.effect_active && !hud.effect_clones;
    let (status_label, status_color) = if clone_active {
        (strs.clone_status_active, AMBER)
    } else if sub_active {
        (strs.status_casting, AMBER)
    } else if hud.sealing && !hud.clone_sealing {
        (strs.status_sealing, AMBER)
    } else {
        (strs.status_armed, GREEN)
    };
    let kind_icon = el()
        .key("effect-icon")
        .size(54.0, 54.0)
        .radius(12.0)
        .fill(PANEL_2)
        .border(1.0, BORDER)
        .center()
        .child(el().key("effect-pixels").size(46.0, 46.0).pixels_fit(&s.kind_pixels[kind.index() as usize], SurfaceFit::Fit));
    let kind_desc = i18n::effect_desc(lang, kind);
    let clone_chip = status_pill_compact(
        if clone_active { strs.clone_status_active } else { strs.clone_status_armed },
        if clone_active { AMBER } else { GREEN },
    )
    .key("clone-status-chip");
    let clone_icon = el()
        .key("clone-icon")
        .size(42.0, 42.0)
        .radius(11.0)
        .fill(if clone_active { AMBER.alpha(0.18) } else { PANEL })
        .border(1.0, if clone_active { AMBER.alpha(0.55) } else { BORDER })
        .center()
        .child(canvas(clone_shape(if clone_active { AMBER } else { MUTED })).key("clone-glyph").size(23.0, 23.0));

    panel_card("effect-card")
        .child(
            row().w_full().center_y()
                .child(overline(strs.effect_overline, FAINT))
                .child(el().grow(1.0))
                .child(status_pill(status_label, status_color)),
        )
        .child(
            row().w_full().gap(10.0).center_y()
                .child(
                    col().gap(2.0).grow(1.0).min_w(0.0)
                        .child(
                            row().gap(5.0).center_y()
                                .child(text("01").font(mono(9.5, 700.0, 1.1)).color(AMBER))
                                .child(el().w(14.0).h(1.0).fill(AMBER.alpha(0.55)))
                                .child(text("変わり身の術").font(cjk(9.8, 600.0, 1.3)).color(MUTED)),
                        )
                        .child(text(strs.effect_title).font(display(17.5, 750.0, 0.0)).color(TEXT))
                        .child(text(kind_desc).font(body(10.8, 450.0).lh(14.5)).color(MUTED).w_full().wrap()),
                )
                .child(kind_icon),
        )
        .child(
            row().w_full().center_y().gap(5.0)
                .child(text(strs.step_seal).font(mono(8.0, 700.0, 1.3)).color(FAINT))
                .child(el().w(9.0).h(1.0).fill(BORDER))
                .child(text(strs.step_hold).font(mono(8.0, 700.0, 1.0)).color(FAINT))
                .child(el().w(9.0).h(1.0).fill(BORDER))
                .child(text(strs.step_poof).font(mono(8.0, 700.0, 1.3)).color(FAINT))
                .child(el().grow(1.0)),
        )
        .child(
            row()
                .key("clone-entry")
                .w_full()
                .gap(9.0)
                .center_y()
                .child(clone_icon)
                .child(
                    col().gap(2.0).grow(1.0).min_w(0.0)
                        .child(
                            row().w_full().center_y().gap(5.0)
                                .child(text("02").font(mono(9.5, 700.0, 1.1)).color(AMBER))
                                .child(el().w(12.0).h(1.0).fill(AMBER.alpha(0.55)))
                                .child(text("影分身の術").font(cjk(9.5, 600.0, 1.2)).color(MUTED))
                                .child(el().grow(1.0))
                                .child(clone_chip),
                        )
                        .child(text(strs.clone_effect_title).font(display(15.5, 750.0, 0.0)).color(if clone_active { AMBER } else { TEXT }))
                        .child(text(strs.clone_effect_desc).font(body(10.4, 450.0).lh(13.8)).color(MUTED).w_full().wrap()),
                ),
        )
}

fn plate_card(s: &State) -> El {
    let hud = &s.hud;
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let (state_label, state_color) = if hud.countdown.is_some() {
        (strs.plate_state_capturing, AMBER)
    } else if hud.plate_locked && hud.plate_clean {
        (strs.plate_state_locked_clean, GREEN)
    } else if hud.plate_locked {
        (strs.plate_state_locked_partial, AMBER)
    } else {
        (strs.plate_state_waiting, FAINT)
    };

    let thumb_inner: El = if s.plate_thumb_serial > 0 {
        el().key("plate-thumb").size(92.0, 68.0).pixels_fit(&s.plate_thumb, SurfaceFit::Fill)
    } else {
        col().key("plate-empty").size(92.0, 68.0).center().gap(2.0)
            .child(canvas(swirl_shape(FAINT)).size(18.0, 18.0))
            .child(text(strs.plate_none).font(mono(7.5, 700.0, 1.1)).color(FAINT))
    };
    let thumb = el()
        .key("plate-thumb-box")
        .size(92.0, 68.0)
        .radius(10.0)
        .fill(PANEL_2)
        .border(1.0, BORDER)
        .clip_rounded(10.0)
        .child(thumb_inner);

    let (title, desc) = if hud.countdown.is_some() {
        (strs.plate_recapturing_title.to_string(), strs.plate_recapturing_desc.to_string())
    } else if hud.plate_locked && hud.plate_clean {
        (
            strs.plate_clean_title.to_string(),
            i18n::plate_clean_desc(lang, s.settings.substitution_kind),
        )
    } else if hud.plate_locked {
        (
            strs.plate_partial_title.to_string(),
            i18n::plate_partial_desc(lang, hud.plate_coverage * 100.0),
        )
    } else if hud.demo {
        (strs.plate_demo_title.to_string(), strs.plate_demo_desc.to_string())
    } else {
        (strs.plate_waiting_title.to_string(), i18n::plate_waiting_desc(lang, hud.plate_coverage * 100.0))
    };
    let cov = hud.plate_coverage.clamp(0.0, 1.0);
    let cov_w = 150.0f32;
    let can_recapture = hud.cam_error.is_none();
    let recapture_label = if hud.plate_locked { strs.recapture_btn } else { strs.capture_btn };

    panel_card("plate-card")
        .child(
            row().w_full().center_y()
                .child(overline(strs.plate_overline, FAINT))
                .child(el().grow(1.0))
                .child(row().center_y().gap(5.0).child(el().size(6.0, 6.0).radius(3.0).fill(state_color)).child(text(state_label).font(mono(9.0, 700.0, 1.1)).color(state_color))),
        )
        .child(
            row().w_full().gap(10.0).center_y()
                .child(thumb)
                .child(
                    col().gap(3.0).grow(1.0).min_w(0.0)
                        .child(text(title).font(body(13.0, 650.0)).color(TEXT).w_full())
                        .child(text(desc).font(body(10.8, 450.0).lh(14.2)).color(MUTED).w_full().wrap())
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
                        .h(34.0)
                        .center_y()
                        .gap(8.0)
                        .px(12.0)
                        .radius(10.0)
                        .fill(PANEL_2)
                        .border(1.0, BORDER)
                        .opacity(if can_recapture { 1.0 } else { 0.45 })
                        .child(canvas(refresh_shape(if can_recapture { TEXT } else { FAINT })).size(14.0, 14.0))
                        .child(text(recapture_label).font(body(12.5, 600.0)).color(if can_recapture { TEXT } else { FAINT }))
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
            if s.settings.sensitivity != sens {
                s.settings.sensitivity = sens;
                s.controls.sensitivity.store(sens.index(), Ordering::Relaxed);
                s.persist_settings();
            }
        })
}

fn toggle_skeleton(s: &mut State) {
    s.settings.show_skeleton = !s.settings.show_skeleton;
    s.controls.show_skeleton.store(s.settings.show_skeleton, Ordering::Relaxed);
    s.persist_settings();
}

fn toggle_mirror(s: &mut State) {
    s.settings.mirror = !s.settings.mirror;
    s.controls.mirror.store(s.settings.mirror, Ordering::Relaxed);
    s.persist_settings();
}

fn toggle_vcam(s: &mut State) {
    s.settings.virtual_camera = !s.settings.virtual_camera;
    s.controls.virtual_camera.store(s.settings.virtual_camera, Ordering::Relaxed);
    s.persist_settings();
}

fn select_kind(s: &mut State, kind: SubstitutionKind) {
    if s.settings.substitution_kind != kind {
        s.settings.substitution_kind = kind;
        s.controls.substitution_kind.store(kind.index(), Ordering::Relaxed);
        s.persist_settings();
    }
}

fn select_language(s: &mut State, language: Language) {
    if s.settings.language != language {
        s.settings.language = language;
        s.persist_settings();
    }
}

fn controls_card(s: &State) -> El {
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let sens = s.settings.sensitivity;
    panel_card("controls-card")
        .child(row().w_full().center_y().child(overline(strs.controls_overline, FAINT)))
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).min_w(0.0).child(text(strs.skeleton_title).font(body(12.5, 600.0)).color(TEXT)).child(text(strs.skeleton_sub).font(body(10.5, 450.0)).color(MUTED)))
                .child(toggle_switch("sw-skeleton", s.settings.show_skeleton, strs.skeleton_toggle_a11y, toggle_skeleton)),
        )
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).min_w(0.0).child(text(strs.mirror_title).font(body(12.5, 600.0)).color(TEXT)).child(text(strs.mirror_sub).font(body(10.5, 450.0)).color(MUTED)))
                .child(toggle_switch("sw-mirror", s.settings.mirror, strs.mirror_toggle_a11y, toggle_mirror)),
        )
        .child(
            row().w_full().center_y().gap(10.0)
                .child(col().gap(1.0).grow(1.0).min_w(0.0).child(text(strs.sensitivity_title).font(body(12.5, 600.0)).color(TEXT)).child(text(strs.sensitivity_sub).font(body(10.5, 450.0)).color(MUTED)))
                .child(
                    row().w(146.0).gap(4.0)
                        .child(seg_button("sens-easy", i18n::sensitivity_label(lang, Sensitivity::Easy), sens == Sensitivity::Easy, Sensitivity::Easy))
                        .child(seg_button("sens-normal", i18n::sensitivity_label(lang, Sensitivity::Normal), sens == Sensitivity::Normal, Sensitivity::Normal))
                        .child(seg_button("sens-strict", i18n::sensitivity_label(lang, Sensitivity::Strict), sens == Sensitivity::Strict, Sensitivity::Strict)),
                ),
        )
        .child(
            row()
                .key("trigger-btn")
                .role("button")
                .label(strs.trigger_a11y)
                .focusable(true)
                .w_full()
                .h(40.0)
                .center_y()
                .gap(8.0)
                .px(14.0)
                .radius(11.0)
                .linear_gradient(0.0, [(0.0, Color { r: 1.0, g: 0.80, b: 0.36, a: 1.0 }), (1.0, ORANGE)])
                .border(1.0, rgba(255, 230, 170, 0.45))
                .shadow(0.0, 5.0, rgba(255, 130, 40, 0.25))
                .press_fill(ORANGE)
                .on_press(|s: &mut State| {
                    s.controls.trigger.store(true, Ordering::Relaxed);
                })
                .child(canvas(seal_shape(INK)).size(16.0, 16.0))
                .child(text(strs.trigger_btn).font(body(13.5, 750.0)).color(INK))
                .child(el().grow(1.0))
                .child(keycap("SPACE")),
        )
        .child(
            row()
                .key("trigger-clones-btn")
                .role("button")
                .label(strs.trigger_clones_a11y)
                .focusable(true)
                .w_full()
                .h(32.0)
                .center_y()
                .gap(8.0)
                .px(12.0)
                .radius(10.0)
                .fill(PANEL_2)
                .border(1.0, BORDER)
                .motion(motion::SNAPPY)
                .on_press(|s: &mut State| {
                    s.controls.trigger_clones.store(true, Ordering::Relaxed);
                })
                .child(canvas(clone_shape(AMBER)).size(15.0, 15.0))
                .child(text(strs.trigger_clones_btn).font(body(12.0, 600.0)).color(TEXT))
                .child(el().grow(1.0))
                .child(keycap("C")),
        )
}

fn footer_row(s: &State) -> El {
    let strs = i18n::strings(s.settings.language);
    let scene_tag = match s.scene {
        Some(SceneKind::Live) => strs.scene_live,
        Some(SceneKind::Seal) => strs.scene_seal,
        Some(SceneKind::Kawarimi) => strs.scene_kawarimi,
        Some(SceneKind::Setup) => strs.scene_setup,
        Some(SceneKind::Clones) => strs.scene_clones,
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

// ---------------------------------------------------------------------------------------------
// Settings modal
// ---------------------------------------------------------------------------------------------

fn hrule() -> El {
    el().w_full().h(1.0).fill(BORDER)
}

fn kind_card(s: &State, kind: SubstitutionKind) -> El {
    let selected = s.settings.substitution_kind == kind;
    let label = i18n::kind_label(s.settings.language, kind);
    let preview = el()
        .key(format!("kind-preview-{}", kind.index()))
        .size(78.0, 62.0)
        .radius(10.0)
        .fill(PANEL)
        .border(1.0, if selected { AMBER.alpha(0.45) } else { BORDER })
        .center()
        .child(
            el()
                .key(format!("kind-pixels-{}", kind.index()))
                .size(66.0, 56.0)
                .pixels_fit(&s.kind_pixels[kind.index() as usize], SurfaceFit::Fit),
        );
    col()
        .key(format!("kind-{}", kind.index()))
        .role("radio")
        .label(label)
        .checked(selected)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .padding(8.0)
        .gap(6.0)
        .radius(14.0)
        .fill(if selected { AMBER.alpha(0.12) } else { PANEL_2 })
        .border(if selected { 1.5 } else { 1.0 }, if selected { AMBER } else { BORDER })
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State| select_kind(s, kind))
        .child(row().w_full().center().child(preview))
        .child(
            row().w_full().center_y().gap(4.0)
                .child(
                    text(label)
                        .font(body(12.0, if selected { 700.0 } else { 550.0 }))
                        .color(if selected { TEXT } else { MUTED }),
                )
                .child(el().grow(1.0))
                .child(el().size(6.0, 6.0).radius(3.0).fill(if selected { AMBER } else { rgba(255, 255, 255, 0.12) })),
        )
}

fn language_button(key: &str, label: &str, language: Language, selected: bool) -> El {
    el()
        .key(key)
        .role("radio")
        .label(label)
        .checked(selected)
        .focusable(true)
        .grow(1.0)
        .h(30.0)
        .center()
        .radius(8.0)
        .fill(if selected { AMBER } else { PANEL_2 })
        .border(1.0, if selected { rgba(255, 220, 150, 0.5) } else { BORDER })
        .motion(motion::SNAPPY)
        .child(text(label).font(body(12.0, if selected { 700.0 } else { 550.0 })).color(if selected { INK } else { MUTED }))
        .on_press(move |s: &mut State| select_language(s, language))
}

fn toggle_row(
    key: &str,
    title: &'static str,
    subtitle: &'static str,
    on: bool,
    a11y: &'static str,
    toggle: fn(&mut State),
) -> El {
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(
            col().gap(1.0).grow(1.0).min_w(0.0)
                .child(text(title).font(body(13.0, 600.0)).color(TEXT))
                .child(text(subtitle).font(body(11.0, 450.0)).color(MUTED)),
        )
        .child(toggle_switch(key, on, a11y, toggle))
}

fn vcam_dot(color: Color) -> El {
    el().size(8.0, 8.0).radius(4.0).fill(color)
}

/// Keep long ffmpeg diagnostics readable inside the modal while preserving the start of the error.
fn truncate_detail(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{head}…")
}

/// Live virtual-camera status shown below the toggle (nothing when the feature is off).
fn vcam_status_block(s: &State) -> Option<El> {
    if !s.settings.virtual_camera {
        return None;
    }
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let hud = &s.hud;
    let mut block = col()
        .key("vcam-status")
        .w_full()
        .padding(12.0)
        .gap(7.0)
        .radius(14.0)
        .fill(PANEL_2)
        .border(1.0, BORDER);

    if hud.vcam_active {
        let device = if hud.vcam_device.is_empty() {
            "Kawarimi Cam".to_string()
        } else {
            hud.vcam_device.clone()
        };
        block = block
            .border(1.0, GREEN.alpha(0.45))
            .child(
                row().w_full().center_y().gap(8.0)
                    .child(vcam_dot(GREEN))
                    .child(text(i18n::vcam_streaming(lang, &device)).font(body(12.5, 650.0)).color(GREEN)),
            )
            .child(text(strs.vcam_meeting_hint).font(body(11.5, 500.0)).color(TEXT).w_full().wrap())
            .child(text(strs.vcam_skeleton_note).font(body(11.0, 450.0)).color(MUTED).w_full().wrap());
    } else if hud.vcam_error.as_deref() == Some("no_device") {
        let (setup_running, setup_result) = {
            let guard = s.vcam_setup.lock().unwrap_or_else(|p| p.into_inner());
            (guard.running, guard.result.clone())
        };
        let load_btn = {
            let btn = el()
                .key("vcam-load-btn")
                .role("button")
                .label(strs.vcam_load_btn)
                .focusable(true)
                .disabled(setup_running)
                .h(34.0)
                .px(14.0)
                .center()
                .radius(10.0)
                .motion(motion::SNAPPY)
                .on_press(|s: &mut State| start_vcam_setup(s))
                .child(
                    text(if setup_running { strs.vcam_loading } else { strs.vcam_load_btn })
                        .font(body(12.5, 700.0))
                        .color(if setup_running { MUTED } else { INK }),
                );
            if setup_running {
                btn.fill(PANEL).border(1.0, BORDER).opacity(0.75)
            } else {
                btn.linear_gradient(0.0, [(0.0, Color { r: 1.0, g: 0.80, b: 0.36, a: 1.0 }), (1.0, ORANGE)])
                    .border(1.0, rgba(255, 230, 170, 0.45))
                    .press_fill(ORANGE)
                    .shadow(0.0, 4.0, rgba(255, 130, 40, 0.22))
            }
        };
        block = block
            .border(1.0, AMBER.alpha(0.45))
            .child(
                row().w_full().center_y().gap(8.0)
                    .child(vcam_dot(AMBER))
                    .child(text(strs.vcam_no_device_title).font(body(12.5, 650.0)).color(TEXT)),
            )
            .child(text(strs.vcam_no_device_instruction).font(body(11.5, 450.0)).color(MUTED).w_full().wrap())
            .child(
                col()
                    .key("vcam-command")
                    .w_full()
                    .padding(8.0)
                    .radius(8.0)
                    .fill(PANEL)
                    .border(1.0, BORDER)
                    .child(text(i18n::vcam_load_command()).font(mono(9.5, 500.0, 0.2)).color(TEXT).w_full().wrap()),
            )
            .child(row().w_full().center_y().child(load_btn));
        if let Some(result) = setup_result {
            match result {
                Ok(()) => {
                    block = block.child(text(strs.vcam_load_ok).font(body(11.5, 600.0)).color(GREEN).w_full().wrap());
                }
                Err(detail) => {
                    block = block.child(
                        text(i18n::vcam_load_failed(lang, detail)).font(body(11.5, 600.0)).color(RED).w_full().wrap(),
                    );
                }
            }
        }
        block = block.child(
            col()
                .key("vcam-permanent")
                .w_full()
                .gap(4.0)
                .child(text(i18n::vcam_permanent_hint(lang)).font(body(10.5, 450.0)).color(FAINT).w_full().wrap())
                .child(text(kawarimi_core::vcam::PERMANENT_CONFIG).font(mono(9.0, 500.0, 0.2)).color(MUTED).w_full().wrap()),
        );
    } else if let Some(err) = hud.vcam_error.as_deref() {
        block = block
            .border(1.0, RED.alpha(0.45))
            .child(
                row().w_full().center_y().gap(8.0)
                    .child(vcam_dot(RED))
                    .child(text(strs.vcam_error_title).font(body(12.5, 650.0)).color(TEXT)),
            )
            .child(text(truncate_detail(err, 320)).font(mono(9.5, 500.0, 0.2)).color(RED).w_full().wrap())
            .child(text(strs.vcam_retry_note).font(body(11.0, 450.0)).color(MUTED).w_full().wrap());
    } else {
        block = block.child(
            row().w_full().center_y().gap(8.0)
                .child(vcam_dot(FAINT))
                .child(text(strs.vcam_starting).font(body(12.0, 500.0)).color(MUTED)),
        );
    }
    Some(block)
}

fn custom_image_block(s: &State) -> Option<El> {
    if s.settings.substitution_kind != SubstitutionKind::Custom {
        return None;
    }
    let lang = s.settings.language;
    let strs = i18n::strings(lang);
    let has_image = s.settings.custom_image.is_some();
    let path_text = match s.settings.custom_image.as_deref() {
        Some(path) => truncate_path(path, 66),
        None => strs.custom_image_none.to_string(),
    };
    let upload_btn = el()
        .key("custom-upload-btn")
        .role("button")
        .label(strs.custom_upload_a11y)
        .focusable(true)
        .grow(1.0)
        .h(34.0)
        .center()
        .radius(10.0)
        .linear_gradient(0.0, [(0.0, Color { r: 1.0, g: 0.80, b: 0.36, a: 1.0 }), (1.0, ORANGE)])
        .border(1.0, rgba(255, 230, 170, 0.45))
        .press_fill(ORANGE)
        .on_press(|s: &mut State, tx: &mut Tx| {
            let lang = s.settings.language;
            let strs = i18n::strings(lang);
            let options = FileDialogOptions {
                title: strs.custom_dialog_title.to_string(),
                ..Default::default()
            }
            .filter(strs.custom_dialog_filter, &["png", "jpg", "jpeg"]);
            tx.open_file(options, |s: &mut State, result, _tx| match result {
                Ok(Some(path)) => {
                    let _ = s.upload_custom_image(&path);
                }
                Ok(None) => {}
                Err(e) => {
                    let lang = s.settings.language;
                    s.custom_error = Some(i18n::custom_image_dialog_failed(lang, e.to_string()));
                }
            });
        })
        .child(text(strs.custom_upload_btn).font(body(12.5, 750.0)).color(INK));
    let remove_btn = el()
        .key("custom-remove-btn")
        .role("button")
        .label(strs.custom_remove_a11y)
        .focusable(true)
        .h(34.0)
        .center()
        .px(12.0)
        .radius(10.0)
        .fill(PANEL)
        .border(1.0, BORDER)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.remove_custom_image())
        .child(text(strs.custom_remove_btn).font(body(12.0, 600.0)).color(TEXT));
    let mut buttons = row().w_full().gap(8.0).center_y().child(upload_btn);
    if has_image {
        buttons = buttons.child(remove_btn);
    }
    let mut block = col()
        .key("custom-image-block")
        .w_full()
        .padding(12.0)
        .gap(7.0)
        .radius(14.0)
        .fill(PANEL_2)
        .border(1.0, if s.custom_error.is_some() { RED.alpha(0.45) } else { BORDER })
        .child(
            row()
                .key("custom-block-header")
                .w_full()
                .center_y()
                .gap(10.0)
                .child(overline(i18n::kind_label(lang, SubstitutionKind::Custom), AMBER))
                .child(el().grow(1.0))
                .child(text(i18n::kind_description(lang, SubstitutionKind::Custom)).font(body(11.0, 450.0)).color(MUTED)),
        )
        .child(
            row()
                .key("custom-block-file")
                .w_full()
                .center_y()
                .gap(8.0)
                .child(text(strs.custom_image_current).font(mono(8.5, 700.0, 1.2)).color(FAINT))
                .child(text(path_text).font(mono(10.0, 500.0, 0.2)).color(if has_image { MUTED } else { FAINT })),
        );
    if let Some(err) = &s.custom_error {
        block = block.child(
            text(err.clone())
                .key("custom-error-line")
                .font(body(11.0, 550.0))
                .color(RED)
                .w_full()
                .wrap(),
        );
    }
    Some(block.child(buttons.key("custom-block-buttons")))
}

fn settings_modal(s: &State) -> El {
    let kind = s.settings.substitution_kind;
    let language = s.settings.language;
    let sens = s.settings.sensitivity;
    let strs = i18n::strings(language);

    let mut kind_rows = col().key("kind-picker").w_full().gap(10.0);
    for chunk in SubstitutionKind::ALL.chunks(3) {
        let mut row_el = row().w_full().gap(10.0);
        for k in chunk {
            row_el = row_el.child(kind_card(s, *k));
        }
        kind_rows = kind_rows.child(row_el);
    }
    let mut language_row = row().w(216.0).gap(4.0);
    for lang in Language::ALL {
        let key = match lang {
            Language::Es => "lang-es",
            Language::En => "lang-en",
        };
        language_row = language_row.child(language_button(key, lang.label(), lang, language == lang));
    }

    let mut object_header = row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(overline(strs.substitution_object_overline, FAINT))
        .child(el().grow(1.0));
    if kind != SubstitutionKind::Custom {
        object_header = object_header
            .child(text(i18n::kind_description(language, kind)).font(body(11.5, 450.0)).color(MUTED));
    }
    let mut scroll_body = col()
        .w_full()
        .gap(10.0)
        .child(object_header)
        .child(kind_rows);
    if let Some(block) = custom_image_block(s) {
        scroll_body = scroll_body.child(block);
    }
    scroll_body = scroll_body
        .child(hrule())
        .child(
            row().w_full().center_y().gap(12.0)
                .child(
                    col().gap(1.0).grow(1.0).min_w(0.0)
                        .child(text(strs.language_title).font(body(13.0, 600.0)).color(TEXT))
                        .child(text(strs.language_sub).font(body(11.0, 450.0)).color(MUTED)),
                )
                .child(language_row),
        )
        .child(hrule())
        .child(
            col().w_full().gap(10.0)
                .child(overline(strs.camera_gesture_overline, FAINT))
                .child(toggle_row(
                    "settings-sw-skeleton",
                    strs.skeleton_title,
                    strs.skeleton_sub,
                    s.settings.show_skeleton,
                    strs.skeleton_toggle_a11y,
                    toggle_skeleton,
                ))
                .child(toggle_row(
                    "settings-sw-mirror",
                    strs.mirror_title,
                    strs.mirror_sub,
                    s.settings.mirror,
                    strs.mirror_toggle_a11y,
                    toggle_mirror,
                ))
                .child(
                    row().w_full().center_y().gap(10.0)
                        .child(
                            col().gap(1.0).grow(1.0).min_w(0.0)
                                .child(text(strs.sensitivity_title).font(body(13.0, 600.0)).color(TEXT))
                                .child(text(strs.sensitivity_sub).font(body(11.0, 450.0)).color(MUTED)),
                        )
                        .child(
                            row().w(186.0).gap(4.0)
                                .child(seg_button("settings-sens-easy", i18n::sensitivity_label(language, Sensitivity::Easy), sens == Sensitivity::Easy, Sensitivity::Easy))
                                .child(seg_button("settings-sens-normal", i18n::sensitivity_label(language, Sensitivity::Normal), sens == Sensitivity::Normal, Sensitivity::Normal))
                                .child(seg_button("settings-sens-strict", i18n::sensitivity_label(language, Sensitivity::Strict), sens == Sensitivity::Strict, Sensitivity::Strict)),
                        ),
                ),
        )
        .child(hrule())
        .child({
            let mut section = col()
                .key("settings-vcam-section")
                .w_full()
                .gap(10.0)
                .child(overline(strs.virtual_camera_overline, FAINT))
                .child(toggle_row(
                    "settings-sw-vcam",
                    strs.virtual_camera_title,
                    strs.virtual_camera_sub,
                    s.settings.virtual_camera,
                    strs.virtual_camera_toggle_a11y,
                    toggle_vcam,
                ));
            if let Some(block) = vcam_status_block(s) {
                section = section.child(block);
            }
            section
        })
        .child(hrule())
        .child(
            row().w_full().center_y().gap(6.0)
                .child(text(strs.autosave_note).font(body(11.0, 450.0)).color(FAINT))
                .child(el().grow(1.0))
                .child(text(i18n::saved_to(language, Settings::path().display())).font(mono(9.0, 500.0, 0.2)).color(FAINT)),
        );

    let modal = col()
        .key("settings-modal")
        .w(780.0)
        .padding(24.0)
        .gap(14.0)
        .radius(24.0)
        .fill(PANEL)
        .border(1.0, BORDER)
        .shadow(0.0, 24.0, rgba(0, 0, 0, 1.0))
        .child(
            row().w_full().center_y().gap(12.0)
                .child(
                    col().gap(2.0).grow(1.0)
                        .child(overline(strs.prefs_overline, AMBER))
                        .child(text(strs.settings_title).font(display(26.0, 800.0, 0.0)).color(TEXT)),
                )
                .child(
                    row()
                        .key("settings-close-btn")
                        .role("button")
                        .label(strs.close_settings_a11y)
                        .focusable(true)
                        .h(36.0)
                        .center_y()
                        .gap(8.0)
                        .px(12.0)
                        .radius(10.0)
                        .fill(PANEL_2)
                        .border(1.0, BORDER)
                        .motion(motion::SNAPPY)
                        .on_press(|s: &mut State| {
                            s.settings_open = false;
                        })
                        .child(text(strs.close_btn).font(body(13.0, 650.0)).color(TEXT))
                        .child(keycap("ESC")),
                ),
        )
        .child(hrule())
        .child(
            col()
                .key("settings-scroll")
                .w_full()
                .max_h(570.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(14.0)
                .child(scroll_body),
        );

    el()
        .key("settings-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(24.0)
        .center()
        .fill(rgba(5, 7, 11, 0.72))
        .backdrop_blur(12.0)
        .child(modal)
}
