//! Loading user-uploaded custom substitution images: fit any PNG/JPEG into the 384x384
//! substitution canvas and produce the RGBA buffer shared with the worker and preview pixels.

use std::path::Path;

use kawarimi_core::sprites::{SubstitutionKind, SubstitutionSprite};
use rune::Pixels;

/// Side length of the fitted substitution sprite canvas (matches the core sprite size).
pub const SPRITE_SIDE: u32 = 384;

/// Placeholder preview pixels shown for the Custom card when no image is loaded.
pub fn placeholder_pixels() -> Pixels {
    let sprite = SubstitutionSprite::build_kind(SubstitutionKind::Custom);
    Pixels::from_rgba(sprite.width, sprite.height, sprite.to_rgba8())
}

/// Wrap already-fitted 384x384 RGBA8 bytes as preview pixels.
pub fn fitted_pixels(fitted: &[u8]) -> Pixels {
    Pixels::from_rgba(SPRITE_SIDE, SPRITE_SIDE, fitted.to_vec())
}

/// Open `path`, fit it into the substitution canvas preserving aspect ratio and return the
/// fitted 384x384 RGBA8 bytes plus preview pixels.
pub fn load_fitted(path: &Path) -> Result<(Vec<u8>, Pixels), String> {
    let opened = image::open(path).map_err(|e| e.to_string())?;
    let rgba = opened.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let sprite = SubstitutionSprite::from_image_rgba(w, h, rgba.as_raw())
        .ok_or_else(|| "invalid image dimensions".to_string())?;
    let fitted = sprite.to_rgba8();
    let expected = (SPRITE_SIDE as usize) * (SPRITE_SIDE as usize) * 4;
    if fitted.len() != expected {
        return Err("unexpected fitted sprite size".to_string());
    }
    let pixels = Pixels::from_rgba(SPRITE_SIDE, SPRITE_SIDE, fitted.clone());
    Ok((fitted, pixels))
}
