use std::fs;
use std::path::{Path, PathBuf};

use oripix_core::types::ColorTypeCode;

use crate::engine::CompressionConfig;

pub const SAMPLE_WIDTH: u32 = 960;
pub const SAMPLE_HEIGHT: u32 = 600;
pub const SAMPLE_FILE_NAME: &str = "sample-demo.png";

/// Generates (or reuses) a rich synthetic photo + UI detail PNG at `%TEMP%\Oripix\sample-demo.png`
/// so first-time users can immediately experience SSIMULACRA2 auto-optimization and Split View
/// without bundling heavy binary assets.
pub fn ensure_sample_demo_png() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("Oripix");
    ensure_sample_demo_png_in(&dir)
}

/// Generates (or reuses) `sample-demo.png` inside an arbitrary directory (for tests & isolated QA).
pub fn ensure_sample_demo_png_in(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create sample directory '{}': {e}", dir.display()))?;
    let path = dir.join(SAMPLE_FILE_NAME);

    if is_valid_existing_png(&path) {
        return Ok(path);
    }

    let png_bytes = generate_sample_demo_png_bytes()?;
    let tmp = dir.join(format!(
        "{SAMPLE_FILE_NAME}.{}.tmp",
        std::process::id()
    ));
    fs::write(&tmp, &png_bytes)
        .map_err(|e| format!("Failed to write temporary sample PNG: {e}"))?;
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to move sample PNG into place: {err}"));
    }
    Ok(path)
}

fn is_valid_existing_png(path: &Path) -> bool {
    const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < 16_384 {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() >= 8 && bytes[..8] == PNG_SIG
}

/// Synthesizes a 960x600 lossless PNG combining:
/// 1. Smooth sunset-to-twilight sky gradient & sun halo (tests banding / dithering)
/// 2. Layered mountain ridges, shimmering water reflection & subtle film grain (tests photographic compression)
/// 3. Crisp glassmorphic overlay card with geometric color swatches, hairlines & bitmap text (tests Text Guard & zoom clarity)
pub fn generate_sample_demo_png_bytes() -> Result<Vec<u8>, String> {
    let w = SAMPLE_WIDTH as usize;
    let h = SAMPLE_HEIGHT as usize;
    let mut canvas = Canvas {
        rgba: vec![0u8; w * h * 4],
        w,
        h,
    };

    let horizon_y = (h as f32) * 0.62;
    let sun_cx = (w as f32) * 0.68;
    let sun_cy = (h as f32) * 0.34;

    // 1. Sky, sun glow, mountain layers & shimmering water with deterministic fine grain
    for y in 0..h {
        let yf = y as f32;
        let v = yf / (h as f32);

        for x in 0..w {
            let xf = x as f32;
            let u = xf / (w as f32);

            // Very subtle deterministic film grain so smooth gradients stay compressible
            let n_seed = ((x as u32).wrapping_mul(374_761_393))
                .wrapping_add((y as u32).wrapping_mul(668_265_263))
                ^ 0x5BF0_3635;
            let n_mix = (n_seed ^ (n_seed >> 13)).wrapping_mul(1_274_126_177);
            let grain = (((n_mix >> 24) as i32) - 128) as f32 * 0.008;

            let (mut r, mut g, mut b) = if yf < horizon_y {
                let sky_t = (yf / horizon_y).clamp(0.0, 1.0);
                // Multi-stop sunset gradient: deep navy -> violet -> coral -> warm gold
                let (r0, g0, b0) = if sky_t < 0.45 {
                    let t = sky_t / 0.45;
                    lerp_rgb((18.0, 30.0, 74.0), (88.0, 56.0, 128.0), t)
                } else if sky_t < 0.80 {
                    let t = (sky_t - 0.45) / 0.35;
                    lerp_rgb((88.0, 56.0, 128.0), (224.0, 114.0, 96.0), t)
                } else {
                    let t = (sky_t - 0.80) / 0.20;
                    lerp_rgb((224.0, 114.0, 96.0), (252.0, 198.0, 118.0), t)
                };

                // Soft glowing sun disc + radial atmospheric halo
                let dx = xf - sun_cx;
                let dy = yf - sun_cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let halo = (-dist / 135.0).exp();
                let disc = if dist < 44.0 {
                    1.0
                } else if dist < 49.0 {
                    (49.0 - dist) / 5.0
                } else {
                    0.0
                };
                let mut cr = r0 + halo * 95.0 + disc * 110.0;
                let mut cg = g0 + halo * 72.0 + disc * 125.0;
                let mut cb = b0 + halo * 38.0 + disc * 90.0;

                // Subtle wispy clouds
                let cloud_wave = ((u * 9.5 + (v * 6.0).sin() * 0.6).sin()
                    * (v * 18.0 - 1.2).cos())
                .max(0.0);
                let cloud_mask = (1.0 - (sky_t - 0.35).abs() * 2.4).max(0.0) * cloud_wave;
                cr = cr * (1.0 - cloud_mask * 0.22) + 255.0 * (cloud_mask * 0.22);
                cg = cg * (1.0 - cloud_mask * 0.22) + 215.0 * (cloud_mask * 0.22);
                cb = cb * (1.0 - cloud_mask * 0.22) + 185.0 * (cloud_mask * 0.22);

                // Far mountain silhouette
                let far_ridge = horizon_y
                    - 88.0
                    - (u * 5.2 + 0.6).sin() * 34.0
                    - (u * 13.5).cos() * 14.0
                    - (u * 27.0).sin() * 5.0;
                // Mid mountain silhouette
                let mid_ridge = horizon_y
                    - 44.0
                    - (u * 7.8 + 2.1).sin() * 28.0
                    - (u * 19.0 + 0.4).cos() * 11.0;

                if yf >= mid_ridge {
                    let shade = ((yf - mid_ridge) / 70.0).clamp(0.0, 1.0);
                    lerp_rgb((36.0, 42.0, 68.0), (20.0, 24.0, 42.0), shade)
                } else if yf >= far_ridge {
                    let shade = ((yf - far_ridge) / 90.0).clamp(0.0, 1.0);
                    lerp_rgb((78.0, 64.0, 108.0), (52.0, 48.0, 82.0), shade)
                } else {
                    (cr, cg, cb)
                }
            } else {
                // Shimmering water reflection below horizon
                let water_t = ((yf - horizon_y) / (h as f32 - horizon_y)).clamp(0.0, 1.0);
                let (base_r, base_g, base_b) =
                    lerp_rgb((96.0, 74.0, 102.0), (16.0, 26.0, 50.0), water_t.powf(0.75));
                let ripple = ((yf * 0.48 + (xf * 0.03).sin() * 2.5).sin() * 0.5 + 0.5).powf(2.0);
                let shimmer_w = 24.0 + water_t * 140.0;
                let sun_ref = (-(xf - sun_cx).abs() / shimmer_w).exp() * (0.45 + 0.55 * ripple);
                (
                    base_r + sun_ref * 175.0,
                    base_g + sun_ref * 135.0,
                    base_b + sun_ref * 68.0,
                )
            };

            r += grain;
            g += grain * 0.9;
            b += grain * 1.1;

            let idx = (y * w + x) * 4;
            canvas.rgba[idx] = r.clamp(0.0, 255.0) as u8;
            canvas.rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            canvas.rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            canvas.rgba[idx + 3] = 255;
        }
    }

    // 2. Crisp foreground glassmorphic UI card (sharp edges, swatches & fine typography)
    let card_x = 46usize;
    let card_y = 330usize;
    let card_w = 432usize;
    let card_h = 224usize;
    canvas.blend_rect(card_x, card_y, card_w, card_h, [15, 22, 36, 205]);
    canvas.stroke_rect(card_x, card_y, card_w, card_h, [120, 205, 250, 220]);
    canvas.stroke_rect(
        card_x + 1,
        card_y + 1,
        card_w - 2,
        card_h - 2,
        [255, 255, 255, 48],
    );

    // Accent bar on left of card
    canvas.blend_rect(card_x + 16, card_y + 18, 6, 44, [56, 189, 248, 255]);

    // Crisp bitmap typography for Text Guard & 200%-400% zoom inspection
    canvas.draw_text(
        card_x + 34,
        card_y + 20,
        "ORIPIX DEMO",
        3,
        [244, 248, 255, 255],
    );
    canvas.draw_text(
        card_x + 34,
        card_y + 48,
        "SSIMULACRA2 PERCEPTUAL TEST",
        2,
        [152, 218, 252, 255],
    );
    canvas.draw_text(
        card_x + 34,
        card_y + 74,
        "PNG / JPEG / WEBP  960X600",
        2,
        [203, 213, 225, 255],
    );

    // 6 vivid color calibration swatches
    let swatches: [[u8; 4]; 6] = [
        [239, 68, 68, 255],   // Red
        [245, 158, 11, 255],  // Amber
        [34, 197, 94, 255],   // Green
        [56, 189, 248, 255],  // Sky
        [99, 102, 241, 255],  // Indigo
        [236, 72, 153, 255],  // Pink
    ];
    for (i, col) in swatches.iter().enumerate() {
        let sx = card_x + 20 + i * 66;
        let sy = card_y + 112;
        canvas.blend_rect(sx, sy, 56, 40, *col);
        canvas.stroke_rect(sx, sy, 56, 40, [255, 255, 255, 160]);
    }

    // Fine 2px checkerboard + crisp diagonal stripe bar (tests sub-pixel edge preservation)
    let strip_x = card_x + 20;
    let strip_y = card_y + 168;
    let strip_w = 392;
    let strip_h = 36;
    for dy in 0..strip_h {
        for dx in 0..strip_w {
            let px_x = strip_x + dx;
            let px_y = strip_y + dy;
            let col = if dx < 120 {
                // Fine 4px checkerboard
                if ((dx / 4) + (dy / 4)) % 2 == 0 {
                    [240, 245, 252, 255]
                } else {
                    [44, 54, 72, 255]
                }
            } else if dx < 260 {
                // Smooth grayscale ramp
                let g = (((dx - 120) as f32 / 139.0) * 255.0).round() as u8;
                [g, g, g, 255]
            } else {
                // Crisp 1px/2px high-contrast diagonal stripes
                if ((dx + dy) / 3) % 2 == 0 {
                    [56, 189, 248, 255]
                } else {
                    [18, 26, 44, 255]
                }
            };
            let idx = (px_y * w + px_x) * 4;
            canvas.rgba[idx..idx + 4].copy_from_slice(&col);
        }
    }
    canvas.stroke_rect(strip_x, strip_y, strip_w, strip_h, [255, 255, 255, 110]);

    // 3. Geometric floating emblem rings in upper-left sky for crisp curved edge detail
    canvas.draw_ring(148.0, 128.0, 52.0, 3.0, [255, 255, 255, 175]);
    canvas.draw_ring(186.0, 142.0, 34.0, 2.5, [56, 189, 248, 210]);

    let frame = oripix_core::decoded::DecodedFrame {
        width: SAMPLE_WIDTH,
        height: SAMPLE_HEIGHT,
        rgba: canvas.rgba,
        has_alpha: false,
        original_color_type: ColorTypeCode::Rgb,
        icc_profile: None,
        exif: None,
    };

    let mut req = CompressionConfig::lossless_png_request();
    // Standard unoptimized PNG (like a typical freshly exported/captured PNG) so
    // first-time users immediately see strong compression savings and SSIMULACRA2 scoring.
    req.options.png.optimization_level = 0;

    let (bytes, _, _) = oripix_core::png_codec::encode_frame_to_png(&frame, &req)
        .map_err(|e| format!("Failed to encode sample demo PNG: {e:?}"))?;

    Ok(bytes)
}

fn lerp_rgb(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

struct Canvas {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
}

impl Canvas {
    fn blend_pixel(&mut self, x: usize, y: usize, col: [u8; 4]) {
        if x >= self.w || y >= self.h {
            return;
        }
        let idx = (y * self.w + x) * 4;
        let a = f32::from(col[3]) / 255.0;
        let inv = 1.0 - a;
        self.rgba[idx] = (f32::from(col[0]) * a + f32::from(self.rgba[idx]) * inv).round() as u8;
        self.rgba[idx + 1] =
            (f32::from(col[1]) * a + f32::from(self.rgba[idx + 1]) * inv).round() as u8;
        self.rgba[idx + 2] =
            (f32::from(col[2]) * a + f32::from(self.rgba[idx + 2]) * inv).round() as u8;
        self.rgba[idx + 3] = 255;
    }

    fn blend_rect(&mut self, x: usize, y: usize, rw: usize, rh: usize, col: [u8; 4]) {
        let x_end = (x + rw).min(self.w);
        let y_end = (y + rh).min(self.h);
        for py in y..y_end {
            for px in x..x_end {
                self.blend_pixel(px, py, col);
            }
        }
    }

    fn stroke_rect(&mut self, x: usize, y: usize, rw: usize, rh: usize, col: [u8; 4]) {
        if rw == 0 || rh == 0 {
            return;
        }
        for px in x..(x + rw).min(self.w) {
            self.blend_pixel(px, y, col);
            self.blend_pixel(px, y + rh - 1, col);
        }
        for py in (y + 1)..(y + rh - 1).min(self.h) {
            self.blend_pixel(x, py, col);
            self.blend_pixel(x + rw - 1, py, col);
        }
    }

    fn draw_ring(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, col: [u8; 4]) {
        let min_x = (cx - radius - thickness - 2.0).max(0.0) as usize;
        let max_x = ((cx + radius + thickness + 2.0) as usize).min(self.w.saturating_sub(1));
        let min_y = (cy - radius - thickness - 2.0).max(0.0) as usize;
        let max_y = ((cy + radius + thickness + 2.0) as usize).min(self.h.saturating_sub(1));
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let d = (((px as f32) - cx).hypot((py as f32) - cy) - radius).abs();
                if d < thickness {
                    let aa = (1.0 - (d / thickness).powf(2.0)).clamp(0.0, 1.0);
                    let mut c = col;
                    c[3] = (f32::from(col[3]) * aa) as u8;
                    self.blend_pixel(px, py, c);
                }
            }
        }
    }

    fn draw_text(
        &mut self,
        start_x: usize,
        start_y: usize,
        text: &str,
        scale: usize,
        col: [u8; 4],
    ) {
        let mut cursor_x = start_x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row_idx, &row_bits) in glyph.iter().enumerate() {
                for col_idx in 0..5usize {
                    if (row_bits & (1 << (4 - col_idx))) != 0 {
                        self.blend_rect(
                            cursor_x + col_idx * scale,
                            start_y + row_idx * scale,
                            scale,
                            scale,
                            col,
                        );
                    }
                }
            }
            cursor_x += 6 * scale;
        }
    }
}

/// Compact 5x7 uppercase + digit + symbol bitmap font (zero font-asset dependencies).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine;

    #[test]
    fn generates_valid_decodable_sample_demo_png_in_dir() {
        let dir = std::env::temp_dir().join(format!(
            "oripix_sample_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&dir);

        let path = ensure_sample_demo_png_in(&dir).unwrap();
        assert!(path.is_file());
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.len() > 20_000, "sample PNG should have realistic detail size");

        let decoded = engine::decode_rgba(&bytes).unwrap();
        assert_eq!(decoded.width, SAMPLE_WIDTH);
        assert_eq!(decoded.height, SAMPLE_HEIGHT);

        // Calling again reuses the cached file cleanly
        let path2 = ensure_sample_demo_png_in(&dir).unwrap();
        assert_eq!(path, path2);

        let _ = fs::remove_dir_all(&dir);
    }
}
