use std::sync::Arc;

use gpui::RenderImage;
use smallvec::smallvec;

const WINDOW_ICON_PNG: &[u8] = include_bytes!("../assets/ebla-512.png");
const BRAND_MARK_PNG: &[u8] = include_bytes!("../assets/ebla-256.png");

/// The X11 window icon, as an RGBA bitmap.
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    image::load_from_memory(WINDOW_ICON_PNG)
        .ok()
        .map(|image| Arc::new(image.into_rgba8()))
}

/// The in-app Ebla tablet mark, ready for GPUI's image primitive.
///
/// GPUI render images are BGRA; PNG decoding produces RGBA, so the red and
/// blue channels are swapped while keeping straight alpha.
pub fn brand_mark() -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(BRAND_MARK_PNG).ok()?.to_rgba8();
    let (width, height) = decoded.dimensions();
    let mut data = decoded.into_raw();
    for pixel in data.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(width, height, data)?;
    Some(Arc::new(RenderImage::new(smallvec![image::Frame::new(image)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_assets_decode() {
        let window = window_icon().expect("window icon should decode");
        assert_eq!(window.dimensions(), (512, 512));
        assert_eq!(window.get_pixel(0, 0)[3], 0, "rounded corner is transparent");

        let mark = brand_mark().expect("brand mark should decode");
        assert_eq!(mark.size(0).width.0, 256);
        assert_eq!(mark.size(0).height.0, 256);
    }
}
