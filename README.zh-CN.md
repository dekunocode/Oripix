# Oripix

[日本語](README.md) | [English](README.en.md) | **简体中文**

**画质如初，体积更轻。**  
一款面向 Windows 的轻量高速本地图片压缩与格式转换桌面工具，内置基于 SSIMULACRA2 感知质量的自动优化引擎、目标大小预设与纯 **Rust + GPUI 0.3.0** 架构。

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Distribution](https://img.shields.io/badge/Distribution-Single%20Portable%20.exe%20(~16.5%20MB)-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT%20(No%20GPL)-blue?style=flat-square)

---

![Oripix 主界面（日语界面示例）](docs/images/hero-ja.png)

## v2.1.0 新功能亮点

- **目标大小 (KB) 二分搜索 ＆ 博客 / 社交 / 邮件预设**：指定大小上限（KB）与长边缩放后自动二分搜索最优质量。新增「博客 / 网页 (`WebP · 1600px · ≤250 KB`)」「X / 社交分享 (`WebP/JPEG · 2048px · ≤500 KB`)」「邮件附件 (`JPEG · 1600px · ≤200 KB`)」一键预设。
- **压缩率排序 ＆ 单张重压图库**：支持按「添加顺序 / 压缩率 从高到低・从低到高 / 文件大小 从大到小」排序，并可在预览面板点击「仅重压此图」快速微调超出目标或需要单独优化的图片。
- **剪贴板 5 秒极速流程（`Ctrl+V` → 压缩 → `Ctrl+C`）**：粘贴截图或图片即刻生成压缩预览，再按 `Ctrl+C`（`CF_DIB`）直接将压缩结果写回剪贴板，随时贴入聊天或文档。
- **命令面板（`Ctrl+K`）**：支持中英文关键词搜索，一键执行预设切换、剪贴板读写、主题 / 语言切换、批量压缩与 SendTo 菜单注册。
- **资源管理器「发送到 (SendTo)」右键注册 / 移除**：在设置面板或命令面板一键切换，右键图片或文件夹即可直接发送至 Oripix。
- **首次启动示例图体验引导**：手头暂无图片时，可点击空界面「使用示例图片试用」一键生成演示图，即刻体验 SSIMULACRA2 自动优化与分屏对比。

## 基础架构优势（自 v2.0.0 起）

- **纯 Rust + GPUI 0.3.0**：直接静态链接 `oripix-core` 原生引擎，基于 Direct3D 11 渲染，秒速启动并支持浅色 / 深色主题切换。
- **单文件便携 `.exe` 仅约 16.5 MB**：免安装、零运行时依赖（较 v1.x 的 48.8 MB 缩减约 66%）。
- **应用内一键自更新（SHA-256 校验）**：从 GitHub Releases 检查更新并通过 `SHA256SUMS.txt` 校验完整性后安全替换。

## 主要特性（Why Oripix?）

- **基于感知质量的自动优化（Smart Auto / SSIMULACRA2）**  
  使用 [`fast-ssim2`](https://crates.io/crates/fast-ssim2) 评估每张图片的 SSIMULACRA2 视觉质量，自动寻找“人眼几乎无法察觉劣化”的最小体积编码；内置文字 / UI 边缘保护、PNG 质量保护无损回退以及 JPEG 4:4:4 自动升级。
- **8 种场景预设 ＋「简易 / 高级设置」一键切换**  
  日常可在**简易**模式直接点选用途卡片；需要微调时可随时切换到**高级设置**，精细控制目标大小 (KB)、长边缩放、各格式质量、调色板色数、色度抽样、优化等级与元数据策略。
- **实时前后对比预览**  
  支持**分屏对比**、**并排对比**、**差异热力图**（显示像素变化比例 `Changed %` 与最大偏差 `Max Δ`），支持缩放平移同步、按住 `Space` 键瞬时切换原图对比以及 `Ctrl+C` 复制压缩后图像。
- **自动选择最小格式 ＆ WebP 推荐**  
  选择「自动选择最小格式」（或「最小体积」预设）时，会在同一感知质量目标下自动比较 PNG / JPEG / WebP 并采用体积最小的输出；预览大图 PNG 时还会温和提示转为 WebP 可进一步节省的容量。
- **6 种语言实时无缝切换（日本語 / English / 简体中文 / 繁體中文 / ไทย / Español）**  
  在右上角「设置」中可在 `自动 (Auto)` 与 6 种界面语言间即时切换，无需重启应用。
- **100% 本地离线・单文件便携・全宽松开源协议**  
  图片数据绝不上传至任何外部服务器（仅在检查或下载应用更新时访问 GitHub Releases）。单文件约 16.5 MB，免安装免运行库；所有依赖库均为 MIT / Apache-2.0 / BSD / Zlib / IJG 等宽松协议，**零 GPL / LGPL / AGPL / MPL 依赖**。

---

## 高级设置与差异热力图（English UI）

以下为英文界面下启用高级设置与差异热力图（深色区域表示与原图一致，青色～琥珀色～洋红表示像素差异）的效果示例：

![Oripix 高级模式与差异热力图（英文界面）](docs/images/advanced-en.png)

---

## 场景预设一览

| 预设模式 | Smart Auto | 适用场景与核心策略 |
|---|---|---|
| **智能自动** (`Smart Auto`) | 开启 (目标 83) | 通用感知质量自动优化，兼顾 JPEG / PNG / WebP 画质与体积，保留色彩配置文件 (`iCCP`/`sRGB`) |
| **博客 / 网页** (`Blog / Web`) | 开启 (目标 78) | **WebP 转换・长边 1600px・目标 ≤250 KB**，显著提升网页加载速度与 LCP |
| **X / 社交分享** (`X / Social`) | 开启 (目标 80) | **自动 WebP/JPEG・长边 2048px・目标 ≤500 KB**，清除 EXIF / GPS 等隐私元数据 |
| **邮件附件** (`Email Attach`) | 开启 (目标 78) | **JPEG 转换・长边 1600px・目标 ≤200 KB**，轻松满足附件大小限制 |
| **UI 与截图** (`UI & Screenshots`) | 开启 (目标 88) | 强化文字与 UI 边缘保护，防止截图和图表文字发虚 |
| **照片归档** (`Photo Archive`) | 开启 (目标 89) | 接近无损的高画质标准，**完整保留 EXIF 与色彩配置文件** |
| **打印与扫描** (`Print & Scan`) | 关闭 (无损) | 零劣化完全无损优化（PNG / TIFF Deflate），完整保留所有元数据 |
| **最小体积** (`Smallest Size`) | 开启 (目标 74) | 在同等感知质量下跨格式（含 WebP）自动挑选体积最小的方案 |

---

## 支持格式与压缩引擎

| 格式 | 输入 | 输出 | 内置引擎与特性 |
|---|---|---|---|
| **PNG** | 支持 | 支持 | `quantizr` (MIT) 2–256 色量化 ＋ `oxipng` (MIT) ＋ Zopfli (Apache-2.0)，支持 APNG 无损回退 |
| **JPEG** | 支持 | 支持 | `mozjpeg` (IJG / Zlib / BSD-3-Clause) Trellis 量化、渐进式编码、4:2:0 / 4:2:2 / 4:4:4 |
| **WebP** | 支持 | 支持 | `webp` / `libwebp-sys` (MIT / BSD-3-Clause) 有损 / 无损、Method 0–6、保留 RIFF `ICCP`/`EXIF`、保护动图 |
| **TIFF** | 支持 | 支持 | `tiff` (MIT) Deflate / LZW / PackBits / 无压缩、保留多页 TIFF、专用 RGBA 预览 |
| **BMP / GIF** | 支持 | 转换 | BMP → PNG、静态 GIF → 优化 PNG（自动保护动态 GIF） |

*安全回退：默认开启「若压缩后体积未减小则保留原文件」，确保同格式压缩不会反而变大。*

---

## 使用说明

### 启动方式（免安装）

1. 从 [Releases](../../releases) 下载 `Oripix.exe`（`win-x64` 单文件版），或参考下方步骤自行从源码构建。
2. 双击 `Oripix.exe` 即可直接运行，无需解压或安装任何依赖。
   - 也支持将图片文件或文件夹直接拖放到 `Oripix.exe` 图标上，或通过命令行参数传入路径启动。
   - **关于 Windows SmartScreen 提示**：由于本项目为未签名的开源单文件可执行程序，首次运行时 Windows Defender SmartScreen 可能会提示「Windows 已保护你的电脑」。确认文件来源后点击「更多信息」→「仍要运行」，或直接从源码构建。

### 添加、对比与输出

1. **添加图片**：将图片或文件夹拖入窗口（支持递归扫描子文件夹），或点击工具栏的「添加文件」「添加文件夹」「粘贴 (`Ctrl+V`)」。
2. **实时预览**：在队列中选中图片即可实时查看预估体积、压缩率及 SSIMULACRA2 视觉质量评分徽章。
3. **3 种输出规则**：
   - **原文件夹（添加后缀）**：如 `photo_min.jpg`
   - **指定文件夹**：支持保留原有子文件夹层级结构
   - **覆盖原文件**：默认开启将原文件备份至 Windows 回收站的安全选项
4. **配置自动保存**：预设、输出规则、主题与语言设置会自动保存至 `%LOCALAPPDATA%\Oripix\settings.json`。

### 快捷键

| 快捷键 | 功能 |
|---|---|
| `Ctrl+K` | 打开命令面板（中英文搜索） |
| `Ctrl+V` | 从剪贴板粘贴图片或图片文件到队列（即刻预览） |
| `Ctrl+C` | 将当前预览的压缩结果复制到剪贴板（`CF_DIB`） |
| `Ctrl+P` | 显示 / 隐藏对比预览面板 |
| `Space`（按住） | 临时切换显示原图（闪烁对比） |
| `F5` | 开始批量压缩 |
| `Esc` | 取消正在进行的压缩 / 关闭命令面板 |
| `Delete` | 从队列中移除选中项 |

---

## 源码构建、测试、审计与发布

**环境要求**：
- Rust（`stable-x86_64-pc-windows-msvc`，支持 Edition 2024）
- Visual Studio Build Tools（MSVC C++ 生成工具 ＋ Windows SDK）

```powershell
# 运行 Rust 工作区单元测试（oripix-core + oripix-app）
cargo test --manifest-path native/Cargo.toml --locked

# 运行 Clippy 静态检查（零警告）
cargo clippy --manifest-path native/Cargo.toml --all-targets --locked -- -D warnings

# 构建 Release 可执行文件（输出路径：native/target/release/Oripix.exe）
cargo build --manifest-path native/Cargo.toml --release --locked

# 宽松开源协议合规检查（CI / 发布前审计）
pwsh -NoProfile -File scripts/check-licenses.ps1

# 重新生成第三方开源协议清单
pwsh -NoProfile -File scripts/generate-third-party-licenses.ps1

# 打包发布 win-x64 单文件 .exe 与 SHA256SUMS.txt（输出路径：artifacts/publish/win-x64/）
pwsh -NoProfile -File scripts/publish-win-x64.ps1
```

## 开源协议

[MIT License](LICENSE)

随应用打包的所有第三方 Rust Crate 协议详情请参阅 [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt)。
