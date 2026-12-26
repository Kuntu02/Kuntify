//! The Kuntify mark. Replace `assets/kuntify_logo.png`, then run `scripts/sync-logo.ps1`
//! so the window, tray, executable, installer, mini player, sidebar and about page all pick up the same picture.

use rust_glass::prelude::*;

/// Circular app icon generated from the single source image.
pub const PNG: &[u8] = include_bytes!("../../../assets/kuntify_icon.png");

pub fn window_icon() -> rust_glass::WindowIcon {
    let img = image::load_from_memory(PNG)
        .map(|img| img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::from_pixel(64, 64, image::Rgba([12, 13, 20, 255])));
    rust_glass::WindowIcon {
        width: 64,
        height: 64,
        rgba: img.into_raw(),
    }
}

/// Decoded mark for the native mini player, as straight RGBA.
pub fn rgba() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

/// The mark scaled into a square, used when the mini player has no cover.
pub fn fit_rgba(dst_w: u32, dst_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(PNG).ok()?.to_rgba8();
    let side = dst_w.min(dst_h).max(1);
    let scaled = image::imageops::resize(&img, side, side, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::from_pixel(dst_w.max(1), dst_h.max(1), image::Rgba([0, 0, 0, 0]));
    let x = (dst_w.saturating_sub(side) / 2) as i64;
    let y = (dst_h.saturating_sub(side) / 2) as i64;
    image::imageops::overlay(&mut canvas, &scaled, x, y);
    Some((canvas.width(), canvas.height(), canvas.into_raw()))
}

thread_local! {
    static IMAGE: std::cell::Cell<Option<ImageId>> = const { std::cell::Cell::new(None) };
}

fn texture(ui: &mut Ui) -> ImageId {
    IMAGE.with(|slot| {
        if let Some(id) = slot.get() {
            return id;
        }
        let img = image::load_from_memory(PNG)
            .map(|img| img.to_rgba8())
            .unwrap_or_else(|_| image::RgbaImage::from_pixel(64, 64, image::Rgba([12, 13, 20, 255])));
        let (w, h) = img.dimensions();
        let id = ui.ctx.add_image(w, h, img.into_raw());
        slot.set(Some(id));
        id
    })
}

/// Draws the mark in `a`. The texture is created once per process.
pub fn draw(ui: &mut Ui, a: Rect) {
    let id = texture(ui);
    ui.painter().image(a, 0., id, crate::ui_kit::UV, Color::WHITE);
}
