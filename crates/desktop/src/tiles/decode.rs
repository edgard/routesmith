use super::{BUDGET, Image, Key};
use gpui_kit::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits};
use routesmith_application::maps::{
    MAX_TILE_BYTES, RasterBatch, RasterFormat, RasterSource, RasterTile,
};
use std::{io::Cursor, sync::Arc, time::Duration};

pub(super) struct Batch {
    pub(super) source: RasterSource,
    pub(super) credit: String,
    pub(super) images: Vec<(Key, Option<Image>)>,
    pub(super) scope_validation: Duration,
}

pub(super) fn batch(batch: RasterBatch, keys: Vec<Key>) -> Batch {
    let mut remaining = BUDGET;
    let images = keys
        .into_iter()
        .zip(batch.images)
        .map(|(key, cell)| (key, cell.and_then(|tile| decode(tile, &mut remaining))))
        .collect();
    Batch {
        source: batch.source,
        credit: batch.credit,
        images,
        scope_validation: batch.scope_validation,
    }
}

/// Tile size is checked against the header, never inferred from compressed
/// length. Decode a single static frame, converting RGBA to GPUI's BGRA.
pub(super) fn decode(tile: RasterTile, remaining: &mut usize) -> Option<Image> {
    if tile.bytes.len() > MAX_TILE_BYTES {
        return None;
    }
    let format = match tile.format {
        RasterFormat::Png => ImageFormat::Png,
        RasterFormat::Jpeg => ImageFormat::Jpeg,
        RasterFormat::WebP => ImageFormat::WebP,
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(tile.bytes), format);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let bytes = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if bytes == 0 || bytes > *remaining || decoder.total_bytes() > 32 * 1024 * 1024 {
        return None;
    }
    let mut pixels = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    *remaining -= bytes;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}
