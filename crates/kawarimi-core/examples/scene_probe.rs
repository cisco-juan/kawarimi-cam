//! Dev probe: render the demo scenes (live, seal, kawarimi) to PNGs.
//! `cargo run -p kawarimi-core --example scene_probe -- /tmp/opencode/scenes`

use kawarimi_core::demo::{DemoKit, demo_hand};
use kawarimi_core::effect::{Compositor, ComposeInput, KawarimiEffect};
use kawarimi_core::gesture::{SealUpdate, seal_features};

fn save(f: &kawarimi_core::frame::RgbFrame, path: &str) {
    let img = image::RgbImage::from_raw(f.width as u32, f.height as u32, f.data.clone()).expect("raw");
    img.save(path).expect("save");
    println!("saved {path}");
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "/tmp/opencode/scenes".into());
    std::fs::create_dir_all(&dir).unwrap();
    let kit = DemoKit::new();
    let mut comp = Compositor::new();
    let mut out = kawarimi_core::frame::RgbFrame::new(640, 480);

    // Live: open hand, no seal.
    let hand_open = demo_hand(false);
    let (frame, mask) = kit.frame(Some(&hand_open));
    let seal0 = SealUpdate { score: 0.04, raw_score: 0.02, progress: 0.0, sealing: false, triggered: false, hand: None, per_hand: vec![0.02] };
    let fx = KawarimiEffect::new();
    let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand_open], seal: Some(&seal0), clone_seal: None, plate: Some(&kit.plate), fx: &fx };
    comp.compose(&input, &mut out);
    save(&out, &format!("{dir}/probe_live.png"));

    // Seal: joined two-finger hand with 68% progress.
    let hand_seal = demo_hand(true);
    let (frame, mask) = kit.frame(Some(&hand_seal));
    let f = seal_features(&hand_seal, 640.0 / 480.0);
    println!("seal features: {:?}", f);
    let seal = SealUpdate { score: f.score, raw_score: f.score, progress: 0.68, sealing: true, triggered: false, hand: Some(0), per_hand: vec![f.score] };
    let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[hand_seal.clone()], seal: Some(&seal), clone_seal: None, plate: Some(&kit.plate), fx: &fx };
    comp.compose(&input, &mut out);
    save(&out, &format!("{dir}/probe_seal.png"));

    // Kawarimi at t = 0.55s: log + smoke + shockwave.
    let (frame, mask) = kit.frame(Some(&demo_hand(true)));
    let mut fx = KawarimiEffect::new();
    fx.trigger_for_mask(&mask, 42);
    fx.t = 0.55;
    let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&kit.plate), fx: &fx };
    comp.compose(&input, &mut out);
    save(&out, &format!("{dir}/probe_kawarimi.png"));
    // Also at t=0.06 (flash/burst) and t=0.20.
    for (name, t) in [("burst", 0.07f32), ("pop", 0.2f32), ("fade", 2.18f32)] {
        fx.t = t;
        let input = ComposeInput { frame: &frame, mask: Some(&mask), hands: &[], seal: None, clone_seal: None, plate: Some(&kit.plate), fx: &fx };
        comp.compose(&input, &mut out);
        save(&out, &format!("{dir}/probe_{name}.png"));
    }
}
