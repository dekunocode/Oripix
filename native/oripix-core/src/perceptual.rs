use std::collections::HashSet;

use fast_ssim2::{PixelDescriptor, PixelSlice, Ssimulacra2Reference};

use crate::decoded::DecodedFrame;

#[derive(Copy, Clone, Debug)]
pub struct ImageAnalysis {
    pub unique_colors_capped: usize,
    pub is_ui_or_text_like: bool,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct TileRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl TileRect {
    fn distance_sq_to(&self, other: &TileRect) -> u64 {
        let cx1 = i64::from(self.x) + i64::from(self.width / 2);
        let cy1 = i64::from(self.y) + i64::from(self.height / 2);
        let cx2 = i64::from(other.x) + i64::from(other.width / 2);
        let cy2 = i64::from(other.y) + i64::from(other.height / 2);
        let dx = cx1 - cx2;
        let dy = cy1 - cy2;
        (dx * dx + dy * dy) as u64
    }
}

struct TileRef {
    rect: TileRect,
    ref_white: Ssimulacra2Reference,
    ref_black: Option<Ssimulacra2Reference>,
    src_alpha: Option<Vec<u8>>,
}

pub struct PerceptualEvaluator {
    img_width: u32,
    img_height: u32,
    has_alpha: bool,
    tiles: Vec<TileRef>,
}

pub fn analyze_frame(frame: &DecodedFrame) -> ImageAnalysis {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 || frame.rgba.len() < w * h * 4 {
        return ImageAnalysis {
            unique_colors_capped: 0,
            is_ui_or_text_like: false,
        };
    }

    let mut colors: HashSet<u32> = HashSet::with_capacity(260);
    for px in frame.rgba.as_chunks::<4>().0 {
        let packed = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
        colors.insert(packed);
        if colors.len() >= 257 {
            break;
        }
    }
    let unique_colors_capped = colors.len();

    if unique_colors_capped <= 256 {
        return ImageAnalysis {
            unique_colors_capped,
            is_ui_or_text_like: true,
        };
    }

    if w < 4 || h < 4 {
        return ImageAnalysis {
            unique_colors_capped,
            is_ui_or_text_like: false,
        };
    }

    let mut flat_pairs = 0u64;
    let mut sharp_edges = 0u64;
    let mut total_pairs = 0u64;

    let step_y = if h > 512 { 2 } else { 1 };
    let step_x = if w > 512 { 2 } else { 1 };

    let mut y = 0usize;
    while y + 1 < h {
        let row = y * w * 4;
        let next_row = (y + 1) * w * 4;
        let mut x = 0usize;
        while x + 1 < w {
            let i = row + x * 4;
            let r = i32::from(frame.rgba[i]);
            let g = i32::from(frame.rgba[i + 1]);
            let b = i32::from(frame.rgba[i + 2]);
            let a = i32::from(frame.rgba[i + 3]);

            // Right neighbor
            let ir = i + 4;
            let dr = (r - i32::from(frame.rgba[ir])).abs();
            let dg = (g - i32::from(frame.rgba[ir + 1])).abs();
            let db = (b - i32::from(frame.rgba[ir + 2])).abs();
            let da = (a - i32::from(frame.rgba[ir + 3])).abs();
            let diff_r = dr.max(dg).max(db).max(da);

            // Bottom neighbor
            let ib = next_row + x * 4;
            let br = (r - i32::from(frame.rgba[ib])).abs();
            let bg = (g - i32::from(frame.rgba[ib + 1])).abs();
            let bb = (b - i32::from(frame.rgba[ib + 2])).abs();
            let ba = (a - i32::from(frame.rgba[ib + 3])).abs();
            let diff_b = br.max(bg).max(bb).max(ba);

            for d in [diff_r, diff_b] {
                total_pairs += 1;
                if d <= 1 {
                    flat_pairs += 1;
                } else if d >= 48 {
                    sharp_edges += 1;
                }
            }

            x += step_x;
        }
        y += step_y;
    }

    let is_ui = if total_pairs > 0 {
        let flat_ratio = flat_pairs as f64 / total_pairs as f64;
        let sharp_ratio = sharp_edges as f64 / total_pairs as f64;
        flat_ratio >= 0.45 && sharp_ratio >= 0.015
    } else {
        false
    };

    ImageAnalysis {
        unique_colors_capped,
        is_ui_or_text_like: is_ui,
    }
}

#[derive(Copy, Clone)]
struct TileCandidateStats {
    rect: TileRect,
    mean_grad: f64,
    max_contrast: f64,
}

fn measure_tile_stats(frame: &DecodedFrame, rect: TileRect) -> TileCandidateStats {
    let w = frame.width as usize;
    let x0 = rect.x as usize;
    let y0 = rect.y as usize;
    let x1 = (rect.x + rect.width) as usize;
    let y1 = (rect.y + rect.height) as usize;

    let mut sum_grad = 0.0f64;
    let mut max_contrast = 0.0f64;
    let mut count = 0u64;

    let mut y = y0;
    while y + 1 < y1 {
        let mut x = x0;
        while x + 1 < x1 {
            let idx = (y * w + x) * 4;
            let idx_r = idx + 4;
            let idx_b = ((y + 1) * w + x) * 4;

            let l0 = 0.299 * f64::from(frame.rgba[idx])
                + 0.587 * f64::from(frame.rgba[idx + 1])
                + 0.114 * f64::from(frame.rgba[idx + 2]);
            let lr = 0.299 * f64::from(frame.rgba[idx_r])
                + 0.587 * f64::from(frame.rgba[idx_r + 1])
                + 0.114 * f64::from(frame.rgba[idx_r + 2]);
            let lb = 0.299 * f64::from(frame.rgba[idx_b])
                + 0.587 * f64::from(frame.rgba[idx_b + 1])
                + 0.114 * f64::from(frame.rgba[idx_b + 2]);

            let g = (l0 - lr).abs() + (l0 - lb).abs();
            sum_grad += g;
            if g > max_contrast {
                max_contrast = g;
            }
            count += 1;
            x += 8;
        }
        y += 8;
    }

    let mean_grad = if count > 0 {
        sum_grad / count as f64
    } else {
        0.0
    };

    TileCandidateStats {
        rect,
        mean_grad,
        max_contrast,
    }
}

pub fn select_eval_tiles(frame: &DecodedFrame, fast: bool) -> Vec<TileRect> {
    let w = frame.width;
    let h = frame.height;
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let total_px = (w as usize).saturating_mul(h as usize);
    let threshold = if fast { 600_000 } else { 2_100_000 };
    if total_px <= threshold {
        return vec![TileRect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        }];
    }

    let tile_w = w.min(512);
    let tile_h = h.min(512);
    let max_x = w - tile_w;
    let max_y = h - tile_h;

    let steps_x = if max_x == 0 { 1 } else { 5u32 };
    let steps_y = if max_y == 0 { 1 } else { 5u32 };

    let mut candidates = Vec::with_capacity((steps_x * steps_y) as usize);
    for sy in 0..steps_y {
        let ty = if steps_y == 1 {
            0
        } else {
            (max_y * sy) / (steps_y - 1)
        };
        for sx in 0..steps_x {
            let tx = if steps_x == 1 {
                0
            } else {
                (max_x * sx) / (steps_x - 1)
            };
            let rect = TileRect {
                x: tx,
                y: ty,
                width: tile_w,
                height: tile_h,
            };
            candidates.push(measure_tile_stats(frame, rect));
        }
    }

    if candidates.is_empty() {
        return vec![TileRect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        }];
    }

    let mut selected: Vec<TileRect> = Vec::with_capacity(4);
    let min_sep_sq = ((tile_w.min(tile_h) / 2) as u64).pow(2);

    // 1. Maximum gradient detail tile
    if let Some(best_grad) = candidates
        .iter()
        .max_by(|a, b| a.mean_grad.total_cmp(&b.mean_grad))
    {
        selected.push(best_grad.rect);
    }

    // 2. Center tile
    let center_rect = TileRect {
        x: max_x / 2,
        y: max_y / 2,
        width: tile_w,
        height: tile_h,
    };
    if !selected.contains(&center_rect) {
        selected.push(center_rect);
    }

    if fast {
        selected.truncate(2);
        return selected;
    }

    // 3. Smooth gradient / low variance region separated from existing selections (banding detection)
    let smooth_candidate = candidates
        .iter()
        .filter(|c| selected.iter().all(|s| c.rect.distance_sq_to(s) >= min_sep_sq))
        .filter(|c| c.mean_grad >= 0.4)
        .min_by(|a, b| a.mean_grad.total_cmp(&b.mean_grad))
        .or_else(|| {
            candidates
                .iter()
                .filter(|c| !selected.contains(&c.rect))
                .min_by(|a, b| a.mean_grad.total_cmp(&b.mean_grad))
        });

    if let Some(smooth) = smooth_candidate
        && !selected.contains(&smooth.rect)
    {
        selected.push(smooth.rect);
    }

    // 4. Separated high-contrast region
    let contrast_candidate = candidates
        .iter()
        .filter(|c| selected.iter().all(|s| c.rect.distance_sq_to(s) >= min_sep_sq))
        .max_by(|a, b| a.max_contrast.total_cmp(&b.max_contrast))
        .or_else(|| {
            candidates
                .iter()
                .filter(|c| !selected.contains(&c.rect))
                .max_by(|a, b| a.max_contrast.total_cmp(&b.max_contrast))
        });

    if let Some(high_c) = contrast_candidate
        && !selected.contains(&high_c.rect)
    {
        selected.push(high_c.rect);
    }

    selected
}

fn extract_tile_rgb(rgba: &[u8], img_width: u32, rect: TileRect, bg_val: u8) -> Vec<u8> {
    let w = img_width as usize;
    let tw = rect.width as usize;
    let th = rect.height as usize;
    let mut rgb = Vec::with_capacity(tw * th * 3);
    let bg = u16::from(bg_val);

    for row in 0..th {
        let y = rect.y as usize + row;
        let start = (y * w + rect.x as usize) * 4;
        let slice = &rgba[start..start + tw * 4];
        for px in slice.as_chunks::<4>().0 {
            let a = u16::from(px[3]);
            if a == 255 {
                rgb.extend_from_slice(&[px[0], px[1], px[2]]);
            } else if a == 0 {
                rgb.extend_from_slice(&[bg_val, bg_val, bg_val]);
            } else {
                let inv = 255 - a;
                let r = ((u16::from(px[0]) * a + bg * inv + 127) / 255) as u8;
                let g = ((u16::from(px[1]) * a + bg * inv + 127) / 255) as u8;
                let b = ((u16::from(px[2]) * a + bg * inv + 127) / 255) as u8;
                rgb.extend_from_slice(&[r, g, b]);
            }
        }
    }
    rgb
}

fn extract_tile_alpha(rgba: &[u8], img_width: u32, rect: TileRect) -> Vec<u8> {
    let w = img_width as usize;
    let tw = rect.width as usize;
    let th = rect.height as usize;
    let mut alpha = Vec::with_capacity(tw * th);

    for row in 0..th {
        let y = rect.y as usize + row;
        let start = (y * w + rect.x as usize) * 4;
        let slice = &rgba[start..start + tw * 4];
        for px in slice.as_chunks::<4>().0 {
            alpha.push(px[3]);
        }
    }
    alpha
}

fn build_reference_for_rgb(rgb: &[u8], width: u32, height: u32) -> Result<Ssimulacra2Reference, String> {
    let slice = PixelSlice::new(
        rgb,
        width,
        height,
        width as usize * 3,
        PixelDescriptor::RGB8_SRGB,
    )
    .map_err(|e| format!("PixelSlice init failed: {e}"))?;
    Ssimulacra2Reference::new(&slice).map_err(|e| format!("SSIMULACRA2 reference init failed: {e}"))
}

fn compare_reference_with_rgb(
    reference: &Ssimulacra2Reference,
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<f64, String> {
    let slice = PixelSlice::new(
        rgb,
        width,
        height,
        width as usize * 3,
        PixelDescriptor::RGB8_SRGB,
    )
    .map_err(|e| format!("PixelSlice init failed: {e}"))?;
    reference
        .compare(&slice)
        .map_err(|e| format!("SSIMULACRA2 compare failed: {e}"))
}

impl PerceptualEvaluator {
    pub fn new(frame: &DecodedFrame, fast: bool) -> Result<Self, String> {
        let rects = select_eval_tiles(frame, fast);
        if rects.is_empty() {
            return Err("Empty frame cannot be evaluated".to_string());
        }

        let mut tiles = Vec::with_capacity(rects.len());
        for rect in rects {
            let rgb_white = extract_tile_rgb(&frame.rgba, frame.width, rect, 255);
            let ref_white = build_reference_for_rgb(&rgb_white, rect.width, rect.height)?;

            let ref_black = if frame.has_alpha && !fast {
                let rgb_black = extract_tile_rgb(&frame.rgba, frame.width, rect, 0);
                Some(build_reference_for_rgb(&rgb_black, rect.width, rect.height)?)
            } else {
                None
            };

            let src_alpha = if frame.has_alpha {
                Some(extract_tile_alpha(&frame.rgba, frame.width, rect))
            } else {
                None
            };

            tiles.push(TileRef {
                rect,
                ref_white,
                ref_black,
                src_alpha,
            });
        }

        Ok(Self {
            img_width: frame.width,
            img_height: frame.height,
            has_alpha: frame.has_alpha,
            tiles,
        })
    }

    pub fn evaluate_rgba(&self, candidate_rgba: &[u8]) -> Result<f32, String> {
        let expected_len = (self.img_width as usize)
            .checked_mul(self.img_height as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| "Image dimensions overflow".to_string())?;
        if candidate_rgba.len() < expected_len {
            return Err("Candidate RGBA buffer shorter than expected".to_string());
        }

        let mut min_score = f64::INFINITY;
        let mut sum_score = 0.0f64;

        for tile in &self.tiles {
            let rgb_w = extract_tile_rgb(candidate_rgba, self.img_width, tile.rect, 255);
            let mut tile_score =
                compare_reference_with_rgb(&tile.ref_white, &rgb_w, tile.rect.width, tile.rect.height)?;

            if let Some(ref_b) = &tile.ref_black {
                let rgb_b = extract_tile_rgb(candidate_rgba, self.img_width, tile.rect, 0);
                let score_b =
                    compare_reference_with_rgb(ref_b, &rgb_b, tile.rect.width, tile.rect.height)?;
                tile_score = tile_score.min(score_b);
            }

            if self.has_alpha
                && let Some(src_a) = &tile.src_alpha
            {
                let dst_a = extract_tile_alpha(candidate_rgba, self.img_width, tile.rect);
                let mut sum_diff = 0u64;
                for (&sa, &da) in src_a.iter().zip(dst_a.iter()) {
                    sum_diff += u64::from(sa.abs_diff(da));
                }
                let mae = sum_diff as f64 / src_a.len().max(1) as f64;
                if mae > 1.0 {
                    let penalty = (mae * 0.8).min(25.0);
                    tile_score -= penalty;
                }
            }

            if tile_score < min_score {
                min_score = tile_score;
            }
            sum_score += tile_score;
        }

        let avg_score = sum_score / self.tiles.len() as f64;
        let combined = if self.tiles.len() == 1 {
            avg_score
        } else {
            min_score * 0.65 + avg_score * 0.35
        };

        Ok((combined as f32).clamp(-100.0, 100.0))
    }
}

pub fn compute_single_score(src: &DecodedFrame, dst_rgba: &[u8], fast: bool) -> Result<f32, String> {
    let evaluator = PerceptualEvaluator::new(src, fast)?;
    evaluator.evaluate_rgba(dst_rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ColorTypeCode;

    fn make_frame(w: u32, h: u32, rgba: Vec<u8>, has_alpha: bool) -> DecodedFrame {
        DecodedFrame {
            width: w,
            height: h,
            rgba,
            has_alpha,
            original_color_type: if has_alpha {
                ColorTypeCode::Rgba
            } else {
                ColorTypeCode::Rgb
            },
            icc_profile: None,
            exif: None,
        }
    }

    #[test]
    fn identical_image_scores_100_including_tiny_sub8x8() {
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                rgba.extend_from_slice(&[(x * 60) as u8, (y * 60) as u8, 128, 255]);
            }
        }
        let frame = make_frame(4, 4, rgba.clone(), false);
        let score = compute_single_score(&frame, &rgba, false).unwrap();
        assert!((score - 100.0).abs() < 0.01, "Expected ~100, got {score}");
    }

    #[test]
    fn alpha_distortion_lowers_perceptual_score() {
        let w = 32u32;
        let h = 32u32;
        let mut src = Vec::with_capacity((w * h * 4) as usize);
        let mut dst = Vec::with_capacity((w * h * 4) as usize);
        for _y in 0..h {
            for x in 0..w {
                let a = ((x * 8) % 256) as u8;
                src.extend_from_slice(&[200, 100, 50, a]);
                let da = if a > 128 { 255 } else { 0 };
                dst.extend_from_slice(&[200, 100, 50, da]);
            }
        }
        let frame = make_frame(w, h, src.clone(), true);
        let identical = compute_single_score(&frame, &src, false).unwrap();
        let degraded = compute_single_score(&frame, &dst, false).unwrap();
        assert!((identical - 100.0).abs() < 0.01);
        assert!(degraded < 90.0, "Expected degraded alpha score < 90, got {degraded}");
    }

    #[test]
    fn ui_image_analysis_detects_flat_and_sharp_edges() {
        let w = 64u32;
        let h = 64u32;
        let mut rgba = vec![245u8; (w * h * 4) as usize];
        // Draw sharp black text-like stripes and subtle anti-aliased shades (>256 colors)
        for y in 8..56 {
            for x in 8..56 {
                let idx = ((y * w + x) * 4) as usize;
                if (y % 6) < 2 {
                    rgba[idx] = 20;
                    rgba[idx + 1] = 20;
                    rgba[idx + 2] = 20;
                } else if y < 20 {
                    // Add >256 unique subtle colors in header gradient
                    rgba[idx] = (180 + x) as u8;
                    rgba[idx + 1] = (180 + y) as u8;
                    rgba[idx + 2] = (190 + (x ^ y) % 40) as u8;
                }
                rgba[idx + 3] = 255;
            }
        }
        let frame = make_frame(w, h, rgba, false);
        let analysis = analyze_frame(&frame);
        assert!(analysis.is_ui_or_text_like);
    }
}
