//! Dev probe: dump the procedural log sprite to PNG for visual inspection.
//! `cargo run -p kawarimi-core --example dump_sprites -- /tmp/opencode/log.png`

use kawarimi_core::sprites::LogSprite;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "/tmp/opencode/log.png".into());
    let sprite = LogSprite::build();
    let rgba = sprite.to_rgba8();
    let img = image::RgbaImage::from_raw(sprite.width, sprite.height, rgba).expect("raw");
    img.save(&out).expect("save");
    println!("saved {out} ({}x{})", sprite.width, sprite.height);
}
