//! Hand landmark types shared by the landmark model, the seal detector and the overlay.

/// One MediaPipe hand landmark. `x`/`y` are normalized to the frame (0..1); `z` is roughly the
/// same scale as `x`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Landmark {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const NUM_LANDMARKS: usize = 21;

/// Wrist, thumb, index, middle, ring, pinky chains (MediaPipe HAND_CONNECTIONS).
pub const HAND_CONNECTIONS: [(usize, usize); 21] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (0, 5),
    (5, 6),
    (6, 7),
    (7, 8),
    (5, 9),
    (9, 10),
    (10, 11),
    (11, 12),
    (9, 13),
    (13, 14),
    (14, 15),
    (15, 16),
    (13, 17),
    (17, 18),
    (18, 19),
    (19, 20),
    (0, 17),
];

/// Fingertip indices in landmark order: thumb, index, middle, ring, pinky.
pub const FINGERTIPS: [usize; 5] = [4, 8, 12, 16, 20];

#[derive(Clone, Debug)]
pub struct Hand {
    /// Screen landmarks normalized to frame width/height, z on the x scale.
    pub landmarks: [Landmark; NUM_LANDMARKS],
    /// Metric world landmarks (meters, origin at the hand center), x/y/z.
    pub world: [Landmark; NUM_LANDMARKS],
    /// Hand-presence probability from the landmark model (0..1).
    pub score: f32,
    /// Model handedness probability (P(Left) in the model's convention, 0..1).
    pub handedness: f32,
}

impl Hand {
    /// Landmark in isotropic workspace coordinates: x scaled by `aspect = width / height`,
    /// y unchanged. Distances and angles computed here are independent of frame aspect ratio.
    #[inline]
    pub fn point(&self, i: usize, aspect: f32) -> [f32; 2] {
        let l = self.landmarks[i];
        [l.x * aspect, l.y]
    }
}
