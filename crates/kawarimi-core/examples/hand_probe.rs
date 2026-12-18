//! Dev probe: run the hand + segmentation models on image files and print a JSON-ish report.
//! `cargo run -p kawarimi-core --example hand_probe -- fixtures/victory.jpg ... --seg`

use kawarimi_core::frame::RgbFrame;
use kawarimi_core::gesture::seal_features;
use kawarimi_core::models::{HandLandmarker, Segmenter};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seg = args.iter().any(|a| a == "--seg");
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let mut hands = HandLandmarker::new(4).expect("hand models");
    let seg_threads: usize = std::env::var("SEG_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let mut segmenter = if seg { Some(Segmenter::new(seg_threads).expect("modnet")) } else { None };

    for path in paths {
        let img = image::open(path).expect("image").to_rgb8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        let frame = RgbFrame { width: w, height: h, data: img.into_raw() };
        let aspect = w as f32 / h as f32;
        let t = std::time::Instant::now();
        let found = hands.detect(&frame, 2).expect("detect");
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        println!("{} ({w}x{h}) detect {ms:.1}ms (palm {:.1}ms, landmarks {:.1}ms) -> {} hand(s)", path, hands.last_palm_ms, hands.last_landmark_ms, found.len());
        for (i, hand) in found.iter().enumerate() {
            let f = seal_features(hand, aspect);
            println!(
                "  hand {i}: score={:.4} handed={:.3} wrist=({:.3},{:.3}) middle_tip=({:.3},{:.3}) seal={:.3} [idx={:.2} mid={:.2} ring_c={:.2} pinky_c={:.2} join={:.2} tip_gap={:.2} dip_gap={:.2}]",
                hand.score,
                hand.handedness,
                hand.landmarks[0].x,
                hand.landmarks[0].y,
                hand.landmarks[12].x,
                hand.landmarks[12].y,
                f.score,
                f.index_extended,
                f.middle_extended,
                f.ring_curled,
                f.pinky_curled,
                f.joined,
                f.tip_gap,
                f.dip_gap
            );
        }
        if let Some(s) = segmenter.as_mut() {
            let t = std::time::Instant::now();
            let mask = s.segment(&frame).expect("segment");
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let bb = mask.bbox(0.5);
            println!(
                "  matte {ms:.1}ms (model {:.1}ms) coverage={:.3} bbox={:?}",
                s.last_ms,
                mask.coverage(0.5),
                bb.map(|b| (b.x0 as u32, b.y0 as u32, b.x1 as u32, b.y1 as u32))
            );
        }
    }
}
