//! Webcam capture through nokhwa (V4L2 on Linux, AVFoundation on macOS, MSMF on Windows).

use nokhwa::pixel_format::RgbAFormat;
use nokhwa::utils::{CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType, Resolution};
use nokhwa::Camera;

use crate::frame::RgbFrame;

pub struct CameraFeed {
    camera: Camera,
    pub width: u32,
    pub height: u32,
}

impl CameraFeed {
    /// Open camera `index`, requesting 640x480 @ 30 fps in a format the decoder understands
    /// (YUYV preferred, the backend picks the closest available).
    pub fn open(index: u32) -> Result<Self, String> {
        let requested = RequestedFormat::new::<RgbAFormat>(RequestedFormatType::Closest(CameraFormat::new(
            Resolution::new(640, 480),
            FrameFormat::YUYV,
            30,
        )));
        let mut camera = Camera::new(CameraIndex::Index(index), requested).map_err(|e| format!("camera {index}: {e}"))?;
        camera.open_stream().map_err(|e| format!("camera stream: {e}"))?;
        let fmt = camera.camera_format();
        let res = fmt.resolution();
        Ok(Self { camera, width: res.width_x, height: res.height_y })
    }

    /// Block until the next frame arrives and return it as packed RGB.
    pub fn next_frame(&mut self) -> Result<RgbFrame, String> {
        let buffer = self.camera.frame().map_err(|e| format!("camera frame: {e}"))?;
        let decoded = buffer.decode_image::<RgbAFormat>().map_err(|e| format!("camera decode: {e}"))?;
        let (w, h) = decoded.dimensions();
        Ok(RgbFrame::from_rgba(w as usize, h as usize, decoded.as_raw()))
    }
}

impl Drop for CameraFeed {
    fn drop(&mut self) {
        let _ = self.camera.stop_stream();
    }
}
