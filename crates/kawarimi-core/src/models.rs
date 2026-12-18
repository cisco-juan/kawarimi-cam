//! ONNX Runtime models: MediaPipe Hands (palm detector + 21-point landmark model, two-stage,
//! with the reference Python pipeline ported 1:1) and MODNet for person matting.
//!
//! Model files are embedded so the binary works from any working directory.

use std::sync::Arc;

use ort::environment::{Environment, init};
use ort::session::Session;
use ort::value::Tensor;

use crate::frame::{Mask, RgbFrame};
use crate::hand::{Hand, Landmark, NUM_LANDMARKS};

const PALM_MODEL: &[u8] = include_bytes!("../../../models/palm_detection_full_Nx3x192x192.onnx");
const LANDMARK_MODEL: &[u8] = include_bytes!("../../../models/hand_landmark_full_Nx3x224x224.onnx");
const MODNET_MODEL: &[u8] = include_bytes!("../../../models/modnet.onnx");

const PALM_INPUT: usize = 192;
const HAND_INPUT: usize = 224;
const ROI_SCALE: f32 = 2.6;
const ROI_SHIFT: f32 = 0.5;
const DETECT_THRESHOLD: f32 = 0.5;
const PRESENCE_THRESHOLD: f32 = 0.5;
const NMS_IOU: f32 = 0.3;

type MResult<T> = Result<T, String>;

fn emsg(context: &str, e: impl std::fmt::Display) -> String {
    format!("{context}: {e}")
}

/// ONNX Runtime allows a single environment per process; sessions share this one.
fn shared_env() -> MResult<Environment> {
    static ENV: std::sync::OnceLock<Result<Environment, String>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| {
        init()
            .with_name("kawarimi-cam")
            .with_telemetry(false)
            .build()
            .map_err(|e| emsg("ort environment", e))
    })
    .clone()
}

fn make_env() -> MResult<Environment> {
    shared_env()
}

fn make_session(env: &Environment, bytes: &[u8], threads: usize, what: &str) -> MResult<Session> {
    let mut builder = Session::builder(env)
        .map_err(|e| emsg(what, e))?
        .with_intra_threads(threads.max(1))
        .unwrap_or_else(|e| e.recover());
    builder.commit_from_memory(bytes).map_err(|e| emsg(what, e))
}

// ---------------------------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Affine2 {
    // [[a, b, tx], [c, d, ty]]
    m: [[f32; 3]; 2],
}

impl Affine2 {
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.m[0][0] * x + self.m[0][1] * y + self.m[0][2], self.m[1][0] * x + self.m[1][1] * y + self.m[1][2])
    }

    fn invert(&self) -> Affine2 {
        let [[a, b, tx], [c, d, ty]] = self.m;
        let det = a * d - b * c;
        let inv_det = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
        let ia = d * inv_det;
        let ib = -b * inv_det;
        let ic = -c * inv_det;
        let id = a * inv_det;
        Affine2 { m: [[ia, ib, -(ia * tx + ib * ty)], [ic, id, -(ic * tx + id * ty)]] }
    }
}

/// Bilinear RGB sample with constant-zero border (matches OpenCV `warpAffine` default).
fn sample_rgb_zero(frame: &RgbFrame, x: f32, y: f32) -> [f32; 3] {
    let w = frame.width as isize;
    let h = frame.height as isize;
    let x0 = x.floor() as isize;
    let y0 = y.floor() as isize;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let mut out = [0.0f32; 3];
    for (oy, wy) in [(0isize, 1.0 - fy), (1, fy)] {
        let sy = y0 + oy;
        if sy < 0 || sy >= h {
            continue;
        }
        for (ox, wx) in [(0isize, 1.0 - fx), (1, fx)] {
            let sx = x0 + ox;
            if sx < 0 || sx >= w {
                continue;
            }
            let p = frame.get(sx as usize, sy as usize);
            let k = wx * wy;
            out[0] += p[0] as f32 * k;
            out[1] += p[1] as f32 * k;
            out[2] += p[2] as f32 * k;
        }
    }
    out
}

/// Warp `frame` through `src_to_dst` into an NCHW RGB blob in 0..1 sized `out x out`.
/// Returns the blob and the inverse affine (crop pixel -> frame pixel).
fn warp_to_blob(frame: &RgbFrame, out: usize, src_to_dst: Affine2) -> (Vec<f32>, Affine2) {
    let inv = src_to_dst.invert();
    let plane = out * out;
    let mut blob = vec![0.0f32; 3 * plane];
    for dy in 0..out {
        for dx in 0..out {
            let (sx, sy) = inv.apply(dx as f32, dy as f32);
            let rgb = sample_rgb_zero(frame, sx, sy);
            let i = dy * out + dx;
            blob[i] = rgb[0] / 255.0;
            blob[plane + i] = rgb[1] / 255.0;
            blob[2 * plane + i] = rgb[2] / 255.0;
        }
    }
    (blob, inv)
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

// ---------------------------------------------------------------------------------------------
// Palm detection (BlazePalm SSD, full)
// ---------------------------------------------------------------------------------------------

/// SSD anchor centers for palm_detection_full at 192x192: strides [8, 16, 16, 16], aspect ratio
/// 1.0 + one interpolated scale per layer, fixed anchor size. Only centers matter.
fn palm_anchors() -> Vec<[f32; 2]> {
    let strides = [8usize, 16, 16, 16];
    let mut anchors = Vec::with_capacity(2016);
    let mut idx = 0;
    while idx < strides.len() {
        let mut last = idx;
        while last < strides.len() && strides[last] == strides[idx] {
            last += 1;
        }
        let repeats = 2 * (last - idx);
        let cells = PALM_INPUT / strides[idx];
        for y in 0..cells {
            for x in 0..cells {
                let c = ((x as f32 + 0.5) / cells as f32, (y as f32 + 0.5) / cells as f32);
                for _ in 0..repeats {
                    anchors.push([c.0, c.1]);
                }
            }
        }
        idx = last;
    }
    anchors
}

/// One palm detection row: (score, cx, cy, width, wrist_x, wrist_y, mcp_x, mcp_y) in frame pixels.
#[derive(Clone, Copy, Debug)]
pub struct Palm {
    pub score: f32,
    pub cx: f32,
    pub cy: f32,
    pub width: f32,
    pub wrist: [f32; 2],
    pub mcp: [f32; 2],
}

/// Decode raw SSD rows + MediaPipe weighted NMS. Inputs are row slices of 18 regressors and 1
/// score logit per anchor; outputs are normalized-to-letterbox blended rows:
/// [score, cx, cy, w, h, kp0x, kp0y, kp2x, kp2y].
fn decode_palms(reg: &[f32], cls: &[f32], anchors: &[[f32; 2]], threshold: f32) -> Vec<[f32; 9]> {
    let n = anchors.len();
    let mut rows: Vec<[f32; 9]> = Vec::new();
    for i in 0..n {
        let score = sigmoid(cls[i]);
        if score < threshold {
            continue;
        }
        let r = &reg[i * 18..i * 18 + 18];
        let a = anchors[i];
        rows.push([
            score,
            r[0] / 192.0 + a[0],
            r[1] / 192.0 + a[1],
            r[2] / 192.0,
            r[3] / 192.0,
            r[4] / 192.0 + a[0],
            r[5] / 192.0 + a[1],
            r[8] / 192.0 + a[0],
            r[9] / 192.0 + a[1],
        ]);
    }
    weighted_nms(rows, NMS_IOU)
}

fn weighted_nms(mut rows: Vec<[f32; 9]>, iou_threshold: f32) -> Vec<[f32; 9]> {
    rows.sort_by(|a, b| b[0].partial_cmp(&a[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    while !rows.is_empty() {
        let top = rows[0];
        let n = rows.len();
        let (tx1, ty1, tx2, ty2) = (top[1] - top[3] * 0.5, top[2] - top[4] * 0.5, top[1] + top[3] * 0.5, top[2] + top[4] * 0.5);
        let mut blended = top;
        let mut sum = [0.0f32; 8];
        let mut wsum = 0.0f32;
        let mut keep = Vec::with_capacity(n);
        for &row in &rows {
            let (x1, y1, x2, y2) = (row[1] - row[3] * 0.5, row[2] - row[4] * 0.5, row[1] + row[3] * 0.5, row[2] + row[4] * 0.5);
            let iw = (x2.min(tx2) - x1.max(tx1)).max(0.0);
            let ih = (y2.min(ty2) - y1.max(ty1)).max(0.0);
            let inter = iw * ih;
            let union = ((x2 - x1) * (y2 - y1) + (tx2 - tx1) * (ty2 - ty1) - inter).max(1e-9);
            let iou = inter / union;
            if iou > iou_threshold {
                for k in 0..8 {
                    sum[k] += row[k + 1] * row[0];
                }
                wsum += row[0];
            } else {
                keep.push(row);
            }
        }
        if wsum > 0.0 {
            for k in 0..8 {
                blended[k + 1] = sum[k] / wsum;
            }
        }
        out.push(blended);
        rows = keep;
    }
    out
}

struct Roi {
    cx: f32,
    cy: f32,
    side: f32,
    angle_deg: f32,
}

/// MediaPipe palm-detection-to-ROI: scale 2.6x, shift half a box toward the fingers, rotate so
/// wrist -> middle MCP points up.
fn palm_roi(palm: &Palm) -> Roi {
    let dx = palm.mcp[0] - palm.wrist[0];
    let dy = palm.mcp[1] - palm.wrist[1];
    let norm = (dx * dx + dy * dy).sqrt();
    let unit = if norm > 0.0 { [dx / norm, dy / norm] } else { [0.0, -1.0] };
    let cx = palm.cx + ROI_SHIFT * palm.width * unit[0];
    let cy = palm.cy + ROI_SHIFT * palm.width * unit[1];
    let angle_deg = unit[1].atan2(unit[0]).to_degrees() + 90.0;
    Roi { cx, cy, side: ROI_SCALE * palm.width, angle_deg }
}

/// Rotation matrix following `cv2.getRotationMatrix2D((cx, cy), angle, out/side)` followed by the
/// center shift used by the reference crop, mapping source pixels -> crop pixels.
fn roi_matrix(roi: &Roi, out: usize) -> Affine2 {
    let scale = out as f32 / roi.side.max(1e-3);
    let rad = roi.angle_deg.to_radians();
    let alpha = scale * rad.cos();
    let beta = scale * rad.sin();
    let (cx, cy) = (roi.cx, roi.cy);
    let mut tx = (1.0 - alpha) * cx - beta * cy;
    let mut ty = beta * cx + (1.0 - alpha) * cy;
    tx += out as f32 / 2.0 - cx;
    ty += out as f32 / 2.0 - cy;
    Affine2 { m: [[alpha, beta, tx], [-beta, alpha, ty]] }
}

pub struct HandLandmarker {
    _env: Environment,
    palm: Session,
    landmark: Session,
    anchors: Vec<[f32; 2]>,
    pub last_palm_ms: f32,
    pub last_landmark_ms: f32,
}

impl HandLandmarker {
    pub fn new(intra_threads: usize) -> MResult<Self> {
        let env = make_env()?;
        let palm = make_session(&env, PALM_MODEL, intra_threads, "palm model")?;
        let landmark = make_session(&env, LANDMARK_MODEL, intra_threads, "hand landmark model")?;
        Ok(Self { _env: env, palm, landmark, anchors: palm_anchors(), last_palm_ms: 0.0, last_landmark_ms: 0.0 })
    }

    /// Detect hands in a frame. Coordinates are normalized to the frame; at most `max_hands`.
    pub fn detect(&mut self, frame: &RgbFrame, max_hands: usize) -> MResult<Vec<Hand>> {
        if frame.width == 0 || frame.height == 0 {
            return Ok(Vec::new());
        }
        let t0 = std::time::Instant::now();
        // Letterbox the frame into 192x192 preserving aspect ratio.
        let w = frame.width as f32;
        let h = frame.height as f32;
        let scale = PALM_INPUT as f32 / w.max(h);
        let pad_x = (PALM_INPUT as f32 - w * scale) / 2.0;
        let pad_y = (PALM_INPUT as f32 - h * scale) / 2.0;
        let letterbox = Affine2 { m: [[scale, 0.0, pad_x], [0.0, scale, pad_y]] };
        let (blob, _inv) = warp_to_blob(frame, PALM_INPUT, letterbox);

        let rows = {
            let input = Tensor::from_array((vec![1i64, 3, PALM_INPUT as i64, PALM_INPUT as i64], blob)).map_err(|e| emsg("palm tensor", e))?;
            let outputs = self.palm.run(ort::inputs!["input" => input]).map_err(|e| emsg("palm run", e))?;
            let (_, reg) = outputs["regressors"].try_extract_tensor::<f32>().map_err(|e| emsg("palm regressors", e))?;
            let (_, cls) = outputs["classificators"].try_extract_tensor::<f32>().map_err(|e| emsg("palm classificators", e))?;
            decode_palms(reg, cls, &self.anchors, DETECT_THRESHOLD)
        };
        self.last_palm_ms = t0.elapsed().as_secs_f32() * 1000.0;

        let unletterbox = |x_norm: f32, y_norm: f32| -> [f32; 2] { [(x_norm * 192.0 - pad_x) / scale, (y_norm * 192.0 - pad_y) / scale] };
        let mut palms: Vec<Palm> = rows
            .iter()
            .map(|r| {
                let c = unletterbox(r[1], r[2]);
                let wrist = unletterbox(r[5], r[6]);
                let mcp = unletterbox(r[7], r[8]);
                Palm {
                    score: r[0],
                    cx: c[0],
                    cy: c[1],
                    width: r[3].max(r[4]) * 192.0 / scale,
                    wrist,
                    mcp,
                }
            })
            .collect();
        palms.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        palms.truncate(max_hands.max(1));

        let t1 = std::time::Instant::now();
        let mut hands = Vec::new();
        for palm in &palms {
            if let Some(hand) = self.landmarks_for_palm(frame, palm)? {
                hands.push(hand);
            }
        }
        self.last_landmark_ms = t1.elapsed().as_secs_f32() * 1000.0;
        Ok(hands)
    }

    fn landmarks_for_palm(&mut self, frame: &RgbFrame, palm: &Palm) -> MResult<Option<Hand>> {
        let roi = palm_roi(palm);
        let matrix = roi_matrix(&roi, HAND_INPUT);
        let (blob, inv) = warp_to_blob(frame, HAND_INPUT, matrix);
        let (screen, presence, handedness, world) = {
            let input = Tensor::from_array((vec![1i64, 3, HAND_INPUT as i64, HAND_INPUT as i64], blob)).map_err(|e| emsg("landmark tensor", e))?;
            let outputs = self.landmark.run(ort::inputs!["input" => input]).map_err(|e| emsg("landmark run", e))?;
            let (_, screen) = outputs["screen_landmarks"].try_extract_tensor::<f32>().map_err(|e| emsg("screen landmarks", e))?;
            let (_, presence) = outputs["presence"].try_extract_tensor::<f32>().map_err(|e| emsg("presence", e))?;
            let (_, handedness) = outputs["handedness"].try_extract_tensor::<f32>().map_err(|e| emsg("handedness", e))?;
            let (_, world) = outputs["world_landmarks"].try_extract_tensor::<f32>().map_err(|e| emsg("world landmarks", e))?;
            (screen.to_vec(), presence[0], handedness[0], world.to_vec())
        };
        if presence < PRESENCE_THRESHOLD {
            return Ok(None);
        }
        let fw = frame.width as f32;
        let fh = frame.height as f32;
        let z_scale = roi.side / HAND_INPUT as f32;
        let mut landmarks = [Landmark::default(); NUM_LANDMARKS];
        let mut world_lm = [Landmark::default(); NUM_LANDMARKS];
        for i in 0..NUM_LANDMARKS {
            let x = screen[i * 3];
            let y = screen[i * 3 + 1];
            let z = screen[i * 3 + 2];
            let (ix, iy) = inv.apply(x, y);
            landmarks[i] = Landmark { x: ix / fw, y: iy / fh, z: z * z_scale / fw };
            world_lm[i] = Landmark { x: world[i * 3], y: world[i * 3 + 1], z: world[i * 3 + 2] };
        }
        Ok(Some(Hand { landmarks, world: world_lm, score: presence, handedness }))
    }
}

/// Full hand pipeline plus MODNet matting. Kept together so one worker thread owns both sessions.
pub struct Engine {
    pub hands: HandLandmarker,
    pub segmenter: Segmenter,
}

impl Engine {
    pub fn new(hand_threads: usize, seg_threads: usize) -> MResult<Self> {
        Ok(Self { hands: HandLandmarker::new(hand_threads)?, segmenter: Segmenter::new(seg_threads)? })
    }
}

// ---------------------------------------------------------------------------------------------
// MODNet person matting
// ---------------------------------------------------------------------------------------------

pub struct Segmenter {
    _env: Environment,
    session: Session,
    /// Target length for the shorter edge of the model input (multiple of 32).
    pub short_side: usize,
    pub last_ms: f32,
}

/// Input size for MODNet: shortest edge `short_side`, both dimensions multiples of 32,
/// preserving aspect ratio.
pub fn modnet_input_size(w: usize, h: usize, short_side: usize) -> (usize, usize) {
    let (w, h) = (w.max(1), h.max(1));
    let scale = short_side as f32 / w.min(h) as f32;
    let round32 = |v: f32| -> usize { (((v / 32.0).round() as usize).max(1)) * 32 };
    (round32(w as f32 * scale), round32(h as f32 * scale))
}

impl Segmenter {
    pub fn new(intra_threads: usize) -> MResult<Self> {
        let env = make_env()?;
        let session = make_session(&env, MODNET_MODEL, intra_threads, "modnet model")?;
        let short_side = std::env::var("KAWARIMI_SEG_SIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(320usize).clamp(128, 1024);
        Ok(Self { _env: env, session, short_side, last_ms: 0.0 })
    }

    /// Soft person matte at the frame's resolution (1 = person, 0 = background).
    pub fn segment(&mut self, frame: &RgbFrame) -> MResult<Mask> {
        let (iw, ih) = modnet_input_size(frame.width, frame.height, self.short_side);
        let resized = frame.resize(iw, ih);
        let plane = iw * ih;
        let mut blob = vec![0.0f32; 3 * plane];
        for (i, px) in resized.data.chunks_exact(3).enumerate() {
            blob[i] = (px[0] as f32 / 255.0 - 0.5) / 0.5;
            blob[plane + i] = (px[1] as f32 / 255.0 - 0.5) / 0.5;
            blob[2 * plane + i] = (px[2] as f32 / 255.0 - 0.5) / 0.5;
        }
        let t0 = std::time::Instant::now();
        let matte = {
            let input = Tensor::from_array((vec![1i64, 3, ih as i64, iw as i64], blob)).map_err(|e| emsg("modnet tensor", e))?;
            let outputs = self.session.run(ort::inputs!["input" => input]).map_err(|e| emsg("modnet run", e))?;
            let (_, out) = outputs["output"].try_extract_tensor::<f32>().map_err(|e| emsg("modnet output", e))?;
            out.to_vec()
        };
        self.last_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let mut small = Mask::new(iw, ih);
        for (i, v) in small.data.iter_mut().enumerate() {
            *v = matte.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        }
        Ok(small.resize(frame.width, frame.height))
    }
}

/// Load a model file into a session directly (used by probes and tests).
pub fn session_from_bytes(bytes: &[u8], threads: usize, what: &str) -> MResult<Session> {
    let env = make_env()?;
    make_session(&env, bytes, threads, what)
}

#[allow(dead_code)]
fn _arc_guard(_: Arc<()>) {}
