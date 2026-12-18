# Third-party notices

Kawarimi Cam links the following third-party software and bundles the model weights and
fixture photos listed below. Full license texts are in `models/licenses/`.

## Software

| Component | Use | License | Source |
| --- | --- | --- | --- |
| Rune (`rune` crate) | Native GPU UI framework (window, layout, text, headless snapshots) | MIT © Anomaly | <https://github.com/anomalyco/rune> |
| `ort` + ONNX Runtime | On-device inference for the embedded ONNX models | MIT / Apache-2.0 (ort); MIT (ONNX Runtime) | <https://github.com/pykeio/ort>, <https://github.com/microsoft/onnxruntime> |
| `nokhwa` | Cross-platform webcam capture (V4L2 / AVFoundation / MSMF) | Apache-2.0 | <https://github.com/l1npengtul/nokhwa> |
| `image` | PNG/JPEG decode + PNG output for tooling and fixtures | MIT / Apache-2.0 | <https://github.com/image-rs/image> |

## Models (embedded in the binary)

| File | What it is | Origin | License |
| --- | --- | --- | --- |
| `models/palm_detection_full_Nx3x192x192.onnx` | MediaPipe BlazePalm palm detector (full) | Google MediaPipe, ONNX conversion by [yakhyo/mediapipe-hand-landmark-onnx](https://github.com/yakhyo/mediapipe-hand-landmark-onnx) | Apache-2.0 |
| `models/hand_landmark_full_Nx3x224x224.onnx` | MediaPipe hand landmark model, 21 keypoints + presence + handedness | Google MediaPipe, ONNX conversion by [yakhyo/mediapipe-hand-landmark-onnx](https://github.com/yakhyo/mediapipe-hand-landmark-onnx) | Apache-2.0 |
| `models/modnet.onnx` | MODNet portrait matting for the person matte | [ZHKKKe/MODNet](https://github.com/ZHKKKe/MODNet), ONNX export from [Xenova/modnet](https://huggingface.co/Xenova/modnet) | Apache-2.0 |

MediaPipe model card: *Hand Tracking (Lite_Full) with Fairness*, Google LLC, Apache-2.0.

## Fixture photos

`fixtures/pointing_up.jpg`, `fixtures/thumb_up.jpg`, `fixtures/victory.jpg` and
`fixtures/woman_hands.jpg` are MediaPipe test assets redistributed through
[yakhyo/mediapipe-hand-landmark-onnx](https://github.com/yakhyo/mediapipe-hand-landmark-onnx)
under Apache-2.0. They are used only by tests and the `--analyze` CLI examples.

## Fonts

No font files are bundled in this repository. The UI uses Rune's embedded Inter for body text
and, when installed on the system, `Inter Display` (display titles) and `Noto Sans CJK JP`
(the 変わり身の術 accent). Rune falls back to Inter when those system fonts are missing.
