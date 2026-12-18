//! Dev probe: show what the background plate looks like when reconstructed from a single frame
//! with a person in it (no clean plate captured).
//! `cargo run -p kawarimi-core --example plate_probe -- frame.png out_prefix`

use kawarimi_core::background::complete_plate;
use kawarimi_core::frame::RgbFrame;
use kawarimi_core::models::Segmenter;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().cloned().unwrap_or_else(|| "frame.png".into());
    let prefix = args.get(1).cloned().unwrap_or_else(|| "/tmp/opencode/plate".into());
    let img = image::open(&path).expect("image").to_rgb8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let frame = RgbFrame { width: w, height: h, data: img.into_raw() };
    let mut seg = Segmenter::new(4).expect("modnet");
    let t = std::time::Instant::now();
    let mask = seg.segment(&frame).expect("segment");
    let seg_ms = t.elapsed().as_secs_f32() * 1000.0;
    let t = std::time::Instant::now();
    let plate = complete_plate(&frame, &mask);
    let fill_ms = t.elapsed().as_secs_f32() * 1000.0;
    let plate_img = image::RgbImage::from_raw(w as u32, h as u32, plate.rgb.clone()).expect("raw");
    plate_img.save(format!("{prefix}_plate.png")).expect("save plate");
    // Matte preview.
    let mut mask_img = image::RgbImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let v = (mask.get(x, y).clamp(0.0, 1.0) * 255.0) as u8;
            mask_img.put_pixel(x as u32, y as u32, image::Rgb([v, v, v]));
        }
    }
    mask_img.save(format!("{prefix}_mask.png")).expect("save mask");
    println!(
        "{}: {}x{} seg={:.1}ms ({}) fill={:.1}ms coverage={:.3} clean={} -> {}_plate.png",
        path, w, h, seg_ms, if seg.last_ms > 0.0 { format!("{:.1}ms", seg.last_ms) } else { "n/a".into() }, fill_ms, plate.coverage, plate.clean, prefix
    );
}
