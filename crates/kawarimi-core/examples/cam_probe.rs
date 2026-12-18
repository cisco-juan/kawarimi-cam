//! Dev probe: grab a few frames from the camera and save one as PNG.
//! `cargo run -p kawarimi-core --example cam_probe -- /tmp/opencode/cam_probe.png 3`

use kawarimi_core::camera::CameraFeed;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().cloned().unwrap_or_else(|| "/tmp/opencode/cam_probe.png".into());
    let count: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut cam = CameraFeed::open(0).expect("open camera");
    println!("opened camera {}x{}", cam.width, cam.height);
    let mut last = None;
    for i in 0..count {
        let t = std::time::Instant::now();
        let frame = cam.next_frame().expect("frame");
        println!("frame {i}: {}x{} in {:.1}ms", frame.width, frame.height, t.elapsed().as_secs_f32() * 1000.0);
        last = Some(frame);
    }
    if let Some(f) = last {
        let img = image::RgbImage::from_raw(f.width as u32, f.height as u32, f.data).expect("raw");
        img.save(&out).expect("save");
        println!("saved {out}");
    }
}
