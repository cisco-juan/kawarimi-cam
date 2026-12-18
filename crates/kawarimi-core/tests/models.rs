//! Integration tests with the real ONNX models on fixture photos (MediaPipe test assets).

use std::path::PathBuf;

use kawarimi_core::frame::RgbFrame;
use kawarimi_core::gesture::{seal_features, SealTracker};
use kawarimi_core::models::{HandLandmarker, Segmenter};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn load(name: &str) -> RgbFrame {
    let img = image::open(fixture(name)).expect("fixture image").to_rgb8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    RgbFrame { width: w, height: h, data: img.into_raw() }
}

#[test]
fn hand_landmarks_are_detected_on_real_photos() {
    let mut det = HandLandmarker::new(4).expect("models load");
    let expectations = [("pointing_up.jpg", 1usize), ("thumb_up.jpg", 1), ("victory.jpg", 1), ("woman_hands.jpg", 2)];
    for (name, want_hands) in expectations {
        let frame = load(name);
        let hands = det.detect(&frame, 2).expect("detect");
        assert_eq!(hands.len(), want_hands, "{name}: expected {want_hands} hand(s)");
        for hand in &hands {
            assert!(hand.score > 0.9, "{name}: presence score {}", hand.score);
            // Every landmark must sit in a plausible region around the image (allow slight overflow).
            for lm in &hand.landmarks {
                assert!(lm.x > -0.3 && lm.x < 1.3 && lm.y > -0.3 && lm.y < 1.3, "{name}: landmark out of range {:?}", (lm.x, lm.y));
            }
        }
    }
}

#[test]
fn victory_sign_does_not_trigger_the_seal_but_the_seal_pose_does() {
    let mut det = HandLandmarker::new(4).expect("models load");
    // victory.jpg: index + middle extended but spread apart -> not the two-finger seal.
    let frame = load("victory.jpg");
    let aspect = frame.width as f32 / frame.height as f32;
    let hands = det.detect(&frame, 2).expect("detect");
    assert_eq!(hands.len(), 1);
    let f = seal_features(&hands[0], aspect);
    assert!(f.index_extended > 0.9 && f.middle_extended > 0.9, "victory extends both fingers: {f:?}");
    assert!(f.ring_curled > 0.9 && f.pinky_curled > 0.9, "victory curls ring + pinky: {f:?}");
    assert!(f.joined < 0.05, "spread fingers must not read as joined: {f:?}");
    assert!(f.score < 0.05, "victory sign seal score: {f:?}");

    // Open hand with all fingers extended is also rejected.
    let frame = load("woman_hands.jpg");
    let aspect = frame.width as f32 / frame.height as f32;
    for hand in det.detect(&frame, 2).expect("detect") {
        let f = seal_features(&hand, aspect);
        assert!(f.score < 0.2, "open hand must not read as a seal: {f:?}");
    }

    // Synthetic joined two-finger seal (from the demo template) scores as a seal and fires.
    let seal = kawarimi_core::demo::demo_hand(true);
    let mut tracker = SealTracker::default();
    let mut fired = 0;
    for _ in 0..20 {
        if tracker.update(std::slice::from_ref(&seal), 640.0 / 480.0, 1.0 / 30.0).triggered {
            fired += 1;
        }
    }
    assert_eq!(fired, 1, "holding the seal fires the substitution once");
}

#[test]
fn modnet_segments_the_person_from_a_photo() {
    let mut seg = Segmenter::new(4).expect("modnet loads");
    let frame = load("woman_hands.jpg");
    let mask = seg.segment(&frame).expect("segment");
    assert_eq!((mask.width, mask.height), (frame.width, frame.height));
    let cov = mask.coverage(0.5);
    assert!(cov > 0.2 && cov < 0.75, "person matte coverage {cov}");
    // The corners (dark studio backdrop) are background, the center is the person.
    assert!(mask.get(2, 2) < 0.2);
    assert!(mask.get(frame.width / 2, frame.height / 2) > 0.5);
    // The matte is deterministic.
    let again = seg.segment(&frame).expect("segment again");
    assert_eq!(mask.data.len(), again.data.len());
    let diff: f32 = mask.data.iter().zip(again.data.iter()).map(|(a, b)| (a - b).abs()).sum::<f32>() / mask.data.len() as f32;
    assert!(diff < 0.01, "matte should be stable across runs, mean diff {diff}");
}
