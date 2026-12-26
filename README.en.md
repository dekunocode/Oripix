# Oripix

[日本語](README.md) | **English** | [简体中文](README.zh-CN.md)

**Keep the look. Drop the weight.**  
A fast, lightweight desktop image compressor and converter for Windows featuring SSIMULACRA2 perceptual auto-optimization, target-size presets, and pure **Rust + GPUI 0.3.0**.

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Distribution](https://img.shields.io/badge/Distribution-Single%20Portable%20.exe%20(~16.5%20MB)-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT%20(No%20GPL)-blue?style=flat-square)

---

![Oripix Advanced Mode & Diff Heatmap (English)](docs/images/advanced-en.png)

## What's New in v2.1.0

- **Target File Size (KB) Binary Search & Blog / Social / Email Presets**: Set a KB budget and max long edge to automatically binary-search quality to fit. Added one-click presets for **Blog / Web** (`WebP · 1600px · ≤250 KB`), **X / Social** (`WebP/JPEG · 2048px · ≤500 KB`), and **Email Attach** (`JPEG · 1600px · ≤200 KB`).
- **Savings Sort & Single-Image Recompress Gallery**: Sort the queue by **Added Order**, **Savings: High → Low / Low → High**, or **Size: Largest First**, and click **Recompress This** directly in the preview pane to fine-tune any single image.
- **5-Second Clipboard Flow (`Ctrl+V` → Compress → `Ctrl+C`)**: Paste a screenshot or image from the clipboard for instant compression preview, then press `Ctrl+C` (`CF_DIB`) to copy the compressed image right back to the clipboard.
- **Command Palette (`Ctrl+K`)**: Fuzzy-search and run presets, clipboard actions, theme/language switches, compression, and SendTo registration in English or Japanese.
- **Explorer "Send to" Registration / Removal**: Toggle right-click **Send to → Oripix** integration in one click from **Settings** or the Command Palette.
- **First-Run Sample Onboarding**: No image handy? Click **Try Sample Image** on the empty screen to generate a synthetic demo PNG and immediately explore SSIMULACRA2 and split comparison.

## Core Architecture (Since v2.0.0)

- **Pure Rust + GPUI 0.3.0**: Statically links `oripix-core` with Direct3D 11 GPU-accelerated rendering and built-in Light / Dark theme switching.
- **~16.5 MB Single Portable `.exe`**: Zero managed runtime or VC++ Redistributable required (down ~66% from v1.x's 48.8 MB).
- **SHA-256 Verified In-App Self-Updater**: Check GitHub Releases and safely update with mandatory `SHA256SUMS.txt` verification.

## Why Oripix?

- **Perceptual Auto-Optimization (Smart Auto / SSIMULACRA2)**  
  Uses [`fast-ssim2`](https://crates.io/crates/fast-ssim2) to search for the smallest encoding that stays visually indistinguishable from the original—complete with text/UI edge detection, PNG quality-guarded lossless fallback, and automatic JPEG 4:4:4 chroma promotion when needed.
- **8 Scenario Presets + Simple / Advanced Switcher**  
  Start fast in **Simple** mode by picking a purpose-built card, or switch to **Advanced** mode anytime to fine-tune target file size (KB), max long edge, per-format quality, palette color count, chroma subsampling, optimization level, and metadata policies.
- **Live Before / After Comparison Preview**  
  Inspect compression results interactively with **Split Compare**, **Side-by-Side**, and **Diff Heatmap** (`Changed %` & `Max Δ`), synced zoom/pan, hold-`Space` flicker compare, and `Ctrl+C` compressed image copy.
- **Auto Best Format & WebP Suggestion**  
  Choose **Auto Best Format** (or the **Smallest Size** preset) to automatically pick the smallest format among PNG / JPEG / WebP at the same perceptual quality target. Large PNG previews also offer a non-intrusive chip estimating extra savings from WebP conversion.
- **Real-Time 6-Language UI Switcher**  
  Switch instantly without restarting between `Auto`, `日本語`, `English`, `简体中文`, `繁體中文`, `ไทย`, and `Español` from the **Settings** menu.
- **100% Offline, Single Portable `.exe`, Permissive Licenses Only**  
  Your images never leave your PC (network access is used only when checking or downloading app updates from GitHub Releases). Distributed as a ~16.5 MB single portable `.exe` with no installer, no runtime setup, and no VC++ Redistributable required. Every dependency uses a permissive license (MIT / Apache-2.0 / BSD / Zlib / IJG); **zero GPL/LGPL/AGPL/MPL crates**.

---

## Simple Mode & Split Comparison (Japanese UI)

Screenshot of **Simple** mode with the scenario cards, target-size preset, live **Split Compare**, perceptual quality badge, and completed batch summary banner:

![Oripix Simple Mode & Split Comparison (Japanese)](docs/images/hero-ja.png)

---

## Scenario Presets

| Preset | Smart Auto | Best For / Key Behavior |
|---|---|---|
| **Smart Auto** | ON (Target 83) | General-purpose perceptual optimization across JPEG / PNG / WebP while preserving color profiles (`iCCP`/`sRGB`). |
| **Blog / Web** | ON (Target 78) | **WebP · Max 1600px · Target ≤250 KB** to shrink web payloads and improve page load speed. |
| **X / Social** | ON (Target 80) | **Auto WebP/JPEG · Max 2048px · Target ≤500 KB**; strips EXIF / GPS and personal metadata. |
| **Email Attach** | ON (Target 78) | **JPEG · Max 1600px · Target ≤200 KB** to reliably fit strict email attachment limits. |
| **UI & Screenshots** | ON (Target 88) | Stronger text/UI edge protection to keep screenshots, diagrams, and crisp typography sharp. |
| **Photo Archive** | ON (Target 89) | Near-lossless visual quality while keeping **all EXIF and color profiles**. |
| **Print & Scan** | OFF (Lossless) | Zero-loss optimization (PNG / TIFF Deflate) with full metadata preserved. |
| **Smallest Size** | ON (Target 74) | Compares formats including WebP and picks the smallest output at the perceptual quality target. |

---

## Supported Formats & Engines

| Format | Input | Output | Engine & Capabilities |
|---|---|---|---|
| **PNG** | Yes | Yes | `quantizr` (MIT) 2–256 color quantization + `oxipng` (MIT) + Zopfli (Apache-2.0); lossless APNG fallback |
| **JPEG** | Yes | Yes | `mozjpeg` (IJG / Zlib / BSD-3-Clause) Trellis quantization, progressive encoding, 4:2:0 / 4:2:2 / 4:4:4 |
| **WebP** | Yes | Yes | `webp` / `libwebp-sys` (MIT / BSD-3-Clause) lossy & lossless, Method 0–6, RIFF `ICCP`/`EXIF` preservation, animated protection |
| **TIFF** | Yes | Yes | `tiff` (MIT) Deflate / LZW / PackBits / Uncompressed, multipage TIFF preservation, dedicated RGBA preview |
| **BMP / GIF** | Yes | Convert | BMP → PNG, static GIF → optimized PNG (animated GIFs protected) |

*Safety fallback: when enabled (default), if same-format compression does not reduce file size, Oripix keeps the original file byte-for-byte.*

---

## Getting Started & Usage

### Launching (No Installation Required)

1. Download `Oripix.exe` (`win-x64` single-file binary) from [Releases](../../releases), or build it from source below.
2. Double-click `Oripix.exe` to launch—no extraction or runtime installation needed.
   - You can also drag and drop image files or folders directly onto `Oripix.exe`, or pass file/folder paths via the command line.
   - **Windows SmartScreen Note**: Because this is an unsigned open-source single executable, Windows Defender SmartScreen may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway** after verifying the file, or build directly from source using the instructions below.

### Adding, Inspecting & Saving Images

1. **Add images**: Drag and drop files or folders (recursive subfolder scan supported), or click **Add Files**, **Add Folders**, or **Paste (`Ctrl+V`)**.
2. **Inspect live preview**: Select any queued item to inspect estimated size, savings percentage, and the SSIMULACRA2 perceptual quality badge.
3. **Choose an output rule**:
   - **Same folder (with suffix)**: e.g., `photo_min.jpg`
   - **Output folder**: optionally preserves relative subfolder hierarchy
   - **Overwrite original**: includes a default-on option to back up originals to the Windows Recycle Bin
4. **Settings persistence**: Presets, output preferences, theme, and language selection are saved automatically to `%LOCALAPPDATA%\Oripix\settings.json`.

### Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Open the Command Palette (English / Japanese search) |
| `Ctrl+V` | Paste clipboard images or image files into the queue (instant preview) |
| `Ctrl+C` | Copy the compressed preview image to the clipboard (`CF_DIB`) |
| `Ctrl+P` | Show or hide the comparison preview pane |
| `Space` (hold) | Temporarily show the original image in preview (flicker compare) |
| `F5` | Run batch compression |
| `Esc` | Cancel running compression / close palette |
| `Delete` | Remove the selected item from the queue |

---

## Build, Test, Audit & Publish

**Prerequisites**:
- Rust (`stable-x86_64-pc-windows-msvc`, Edition 2024)
- Visual Studio Build Tools (MSVC C++ build tools + Windows SDK)

```powershell
# Run Rust workspace unit tests (oripix-core + oripix-app)
cargo test --manifest-path native/Cargo.toml --locked

# Run Clippy static analysis (zero warnings)
cargo clippy --manifest-path native/Cargo.toml --all-targets --locked -- -D warnings

# Build release executable (output: native/target/release/Oripix.exe)
cargo build --manifest-path native/Cargo.toml --release --locked

# Audit permissive licenses (CI / pre-release check)
pwsh -NoProfile -File scripts/check-licenses.ps1

# Regenerate third-party license notice
pwsh -NoProfile -File scripts/generate-third-party-licenses.ps1

# Publish win-x64 single-file .exe + SHA256SUMS.txt (output: artifacts/publish/win-x64/)
pwsh -NoProfile -File scripts/publish-win-x64.ps1
```

## License

[MIT License](LICENSE)

See [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) for the full list of bundled Rust crates and their licenses.
