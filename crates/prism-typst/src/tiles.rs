//! Automatic vertical tile slicing for tall Typst raster bitmaps.
//!
//! Slices arbitrarily tall straight-alpha RGBA8 rasters into contiguous strips
//! (`<= 1024 px` default, hard-capped at `2044 px` per side) for Prism's `2048×2048`
//! GPU texture atlas with zero overlap and zero seam artifacts.

use crate::selection::TypstTextSpan;

/// Safe maximum texture dimension per tile side for Prism's `2048×2048` GPU atlas.
pub const MAX_GPU_ATLAS_TILE_SIDE_PX: u32 = 2044;

/// Default maximum vertical height per tile (`768 px <= 1024 px`), leaving `512 px`
/// of atlas headroom when two visible tiles are uploaded alongside UI glyphs.
pub const DEFAULT_MAX_TILE_HEIGHT_PX: u32 = 768;

/// A single contiguous horizontal slice of a rendered Typst document.
#[derive(Debug, Clone)]
pub struct TypstTile {
    pub index: usize,
    pub y_offset_px: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba_straight: Vec<u8>,
}

impl TypstTile {
    pub fn logical_width_pt(&self, pixel_per_pt: f32) -> f32 { (self.width_px as f32) / pixel_per_pt }
    pub fn logical_height_pt(&self, pixel_per_pt: f32) -> f32 { (self.height_px as f32) / pixel_per_pt }
    pub fn logical_y_offset_pt(&self, pixel_per_pt: f32) -> f32 { (self.y_offset_px as f32) / pixel_per_pt }
}

/// Output of `TypstEngine::render_tiled`: GPU-atlas-safe tiles + logical-pt text spans.
#[derive(Debug, Clone)]
pub struct TypstTiledDocument {
    pub total_width_px: u32,
    pub total_height_px: u32,
    pub pixel_per_pt: f32,
    pub tile_max_height_px: u32,
    pub tiles: Vec<TypstTile>,
    pub text_spans: Vec<TypstTextSpan>,
    pub layout_ms: f64,
    pub raster_ms: f64,
    pub page_count: usize,
}

impl TypstTiledDocument {
    pub fn logical_width_pt(&self) -> f32 { (self.total_width_px as f32) / self.pixel_per_pt }
    pub fn logical_height_pt(&self) -> f32 { (self.total_height_px as f32) / self.pixel_per_pt }

    /// Returns only the contiguous tiles intersecting `[scroll_y_pt, scroll_y_pt + viewport_h_pt]`,
    /// keeping simultaneous GPU atlas occupancy minimal for arbitrarily tall documents.
    pub fn visible_tiles(&self, scroll_y_pt: f32, viewport_h_pt: f32) -> &[TypstTile] {
        let view_top = scroll_y_pt.max(0.0);
        let view_bot = (scroll_y_pt + viewport_h_pt.max(0.0)).max(view_top);
        let first = self
            .tiles
            .iter()
            .position(|t| t.logical_y_offset_pt(self.pixel_per_pt) + t.logical_height_pt(self.pixel_per_pt) > view_top);
        let Some(start) = first else {
            return &[];
        };
        let end = self.tiles[start..]
            .iter()
            .position(|t| t.logical_y_offset_pt(self.pixel_per_pt) >= view_bot)
            .map_or(self.tiles.len(), |rel| start + rel);
        &self.tiles[start..end]
    }
}

/// Slices a straight-alpha RGBA8 raster buffer vertically into contiguous strips,
/// guaranteeing every tile satisfies `width_px <= MAX_GPU_ATLAS_TILE_SIDE_PX` and
/// `height_px <= max_tile_height_px.min(MAX_GPU_ATLAS_TILE_SIDE_PX)`.
pub fn slice_rgba_vertical(
    width_px: u32,
    height_px: u32,
    rgba_straight: &[u8],
    max_tile_height_px: u32,
) -> Result<(Vec<TypstTile>, u32), String> {
    if width_px == 0 || height_px == 0 {
        return Err(format!("invalid bitmap dimensions: {width_px}x{height_px}"));
    }
    if width_px > MAX_GPU_ATLAS_TILE_SIDE_PX {
        return Err(format!(
            "bitmap width {width_px} px exceeds GPU atlas tile ceiling ({MAX_GPU_ATLAS_TILE_SIDE_PX} px)"
        ));
    }
    if max_tile_height_px == 0 {
        return Err("max_tile_height_px must be >= 1".to_owned());
    }

    let row_bytes = (width_px as usize)
        .checked_mul(4)
        .ok_or_else(|| "bitmap row byte count overflow".to_owned())?;
    let expected_bytes = row_bytes
        .checked_mul(height_px as usize)
        .ok_or_else(|| "bitmap total byte count overflow".to_owned())?;
    if rgba_straight.len() != expected_bytes {
        return Err(format!(
            "RGBA buffer length mismatch: got {} bytes, expected {} for {}x{}",
            rgba_straight.len(),
            expected_bytes,
            width_px,
            height_px
        ));
    }

    let effective_max_h = max_tile_height_px.min(MAX_GPU_ATLAS_TILE_SIDE_PX);
    let tile_count = height_px.div_ceil(effective_max_h) as usize;
    let mut tiles = Vec::with_capacity(tile_count);

    let mut y_offset_px = 0u32;
    let mut index = 0usize;
    while y_offset_px < height_px {
        let tile_h = (height_px - y_offset_px).min(effective_max_h);
        let start_byte = (y_offset_px as usize) * row_bytes;
        let end_byte = start_byte + (tile_h as usize) * row_bytes;
        tiles.push(TypstTile {
            index,
            y_offset_px,
            width_px,
            height_px: tile_h,
            rgba_straight: rgba_straight[start_byte..end_byte].to_vec(),
        });
        y_offset_px += tile_h;
        index += 1;
    }

    Ok((tiles, effective_max_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_tall_bitmap_with_exact_seam_continuity() {
        let width_px = 16u32;
        let height_px = 2700u32;
        let row_bytes = (width_px as usize) * 4;
        let mut rgba = vec![0u8; row_bytes * (height_px as usize)];
        for y in 0..height_px {
            let row_start = (y as usize) * row_bytes;
            let r = (y & 0xFF) as u8;
            let g = ((y >> 8) & 0xFF) as u8;
            for x in 0..width_px {
                let px = row_start + (x as usize) * 4;
                rgba[px] = r;
                rgba[px + 1] = g;
                rgba[px + 2] = (x & 0xFF) as u8;
                rgba[px + 3] = 255;
            }
        }

        let (tiles, eff_max) =
            slice_rgba_vertical(width_px, height_px, &rgba, 1024).expect("slice tall rgba");
        assert_eq!(eff_max, 1024);
        assert_eq!(tiles.len(), 3);
        assert_eq!(tiles[0].y_offset_px, 0);
        assert_eq!(tiles[0].height_px, 1024);
        assert_eq!(tiles[1].y_offset_px, 1024);
        assert_eq!(tiles[1].height_px, 1024);
        assert_eq!(tiles[2].y_offset_px, 2048);
        assert_eq!(tiles[2].height_px, 652);
        assert_eq!(tiles.iter().map(|t| t.height_px).sum::<u32>(), height_px);

        // Verify exact row continuity across the 1023 -> 1024 and 2047 -> 2048 seams.
        let mut reconstructed = Vec::with_capacity(rgba.len());
        for (i, tile) in tiles.iter().enumerate() {
            assert_eq!(tile.index, i);
            assert_eq!(tile.width_px, width_px);
            reconstructed.extend_from_slice(&tile.rgba_straight);
        }
        assert_eq!(reconstructed, rgba, "reconstructed tiles must match source byte-for-byte");
    }

    #[test]
    fn clamps_requested_height_and_rejects_oversized_width() {
        let rgba = vec![255u8; 4 * 4 * 10];
        let (tiles, eff_max) =
            slice_rgba_vertical(4, 10, &rgba, 4096).expect("clamps max height");
        assert_eq!(eff_max, MAX_GPU_ATLAS_TILE_SIDE_PX);
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].height_px, 10);

        let err = slice_rgba_vertical(MAX_GPU_ATLAS_TILE_SIDE_PX + 1, 1, &[], 1024)
            .expect_err("must reject width > atlas ceiling");
        assert!(err.contains("exceeds GPU atlas"));
    }
}
