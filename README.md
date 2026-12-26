# Oripix

**日本語** | [English](README.en.md) | [简体中文](README.zh-CN.md)

**見た目はそのまま、容量だけを軽く。**  
SSIMULACRA2 による知覚品質ベースの自動最適化と用途別プリセットを備えた、Windows 向けの軽量・高速な画像圧縮＆変換デスクトップアプリです。

*Fast, offline, single-executable Windows image compressor & converter — pure Rust + GPUI 0.3.0 (~16.5 MB, instant startup, 100% permissive licenses).*

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Distribution](https://img.shields.io/badge/Distribution-Single%20Portable%20.exe%20(~16.5%20MB)-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT%20(No%20GPL)-blue?style=flat-square)

---

![Oripix Main Screen (Japanese)](docs/images/hero-ja.png)

## v2.1.0 の新機能

- **目標容量 (KB) 二分探索 ＆ ブログ / SNS / メールプリセット**: 上限サイズ（KB）と長辺リサイズを指定すると品質を自動二分探索して予算内に収めます。「ブログ用 (`WebP · 1600px · ≤250 KB`)」「X / SNS 用 (`WebP/JPEG · 2048px · ≤500 KB`)」「メール添付用 (`JPEG · 1600px · ≤200 KB`)」のワンクリックプリセットを追加しました。
- **削減率ソート ＆ 個別再圧縮ギャラリー**: キューを「追加順 / 削減率 高い順・低い順 / 元サイズ 大きい順」で並び替えでき、プレビューから「この画像だけ再圧縮」して目標超過画像や気になる 1 枚だけを素早く調整できます。
- **クリップボード 5 秒フロー (`Ctrl+V` → 圧縮 → `Ctrl+C`)**: クリップボードのスクショや画像を貼り付けると即座に圧縮プレビューを生成し、そのまま `Ctrl+C` (`CF_DIB`) で圧縮後画像をコピーしてチャットや記事へ貼り付けられます。
- **コマンドパレット (`Ctrl+K`)**: プリセット切替、クリップボード貼り付け／コピー、テーマ・言語切替、圧縮実行、SendTo 登録などを英語／日本語のキーワードで即座に検索・実行できます。
- **エクスプローラー「送る (SendTo)」右クリック登録 / 解除**: 設定画面およびコマンドパレットから 1 クリックで登録・解除でき、エクスプローラーで画像やフォルダを右クリックして直接 Oripix へ送れます。
- **初回サンプル試用オンボーディング**: 画像が手元になくても、空画面の「サンプル画像で試す」ボタンから合成デモ画像を即座に生成し、SSIMULACRA2 自動最適化とスプリット比較を体験できます。

## v2.0.0 からの基盤刷新

- **Rust + GPUI 0.3.0 への全面移行**: ネイティブ圧縮エンジン（`oripix-core`）を直接静的リンクし、起動速度と Direct3D 11 GPU 描画を大幅に向上しました。
- **約 16.5 MB の単一ポータブル `.exe`**: 追加ランタイムや VC++ 再頒布可能パッケージ不要（v1.x の 48.8 MB から約 66% 削減）。
- **アプリ内ワンクリック自己更新（SHA-256 検証付き）**: GitHub Releases の `SHA256SUMS.txt` で検証したうえで安全に更新できます。

## 主な特徴（Why Oripix?）

- **知覚品質ベースの自動最適化（Smart Auto / SSIMULACRA2）**
  [`fast-ssim2`](https://crates.io/crates/fast-ssim2) による SSIMULACRA2 評価で、「人の目で劣化を感じにくい境界」を画像ごとに自動探索して最小サイズへ圧縮します。文字・UI エッジ検出、PNG の品質保護可逆フォールバック、JPEG の 4:4:4 自動昇格も内蔵しています。
- **8 つの用途別シナリオモード ＋「かんたん／詳細設定」切替**
  普段は目的カードを選ぶだけの「かんたん」モードで迷わず圧縮でき、必要になったときだけ「詳細設定」へ切り替えて目標容量（KB）、長辺リサイズ、各フォーマットの品質・色数・サブサンプリング・メタデータ等を細かく制御できます。
- **リアルタイム前後比較プレビュー**
  スプリット比較・並べて比較・差分ヒートマップの 3 モードに加え、ズーム／パン同期、`Space` キー長押しでの元画像フリッカー比較、`Ctrl+C` での圧縮後画像コピーに対応しています。
- **最適フォーマット自動選択 ＆ WebP 提案**
  出力形式を「最小形式を自動選択」にする（または「とにかく最小容量」プリセットを選ぶ）と、同一知覚品質で最も軽くなる形式（PNG / JPEG / WebP）を自動採用します。大容量 PNG プレビュー時には、WebP 変換でさらに削減できる見込みも非割り込みチップで提案します。
- **6 言語リアルタイム切替（日本語 / English / 简体中文 / 繁體中文 / ไทย / Español）**
  右上の「設定」から `自動 (Auto)` および 6 言語をアプリ再起動なしで即座に切り替えられます。
- **完全オフライン・単一 `.exe`・パーミッシブライセンスのみ**
  画像が外部サーバーへ送信されることはありません（アップデート確認時のみ GitHub Releases API へ接続します）。約 16.5 MB の単一ポータブル `.exe` として動作し、追加ランタイムや VC++ 再頒布可能パッケージのインストールは不要です。依存クレートはすべて MIT / Apache-2.0 / BSD / Zlib / IJG 等のみで、GPL 系ライブラリは一切使用していません。

---

## 詳細設定＆差分ヒートマップ（English UI）

英語 UI・詳細設定モード・差分ヒートマップ（暗い背景＝元画像と一致／シアン〜アンバー〜マゼンタ＝画素差分）表示時の画面例です。

![Oripix Advanced Mode & Diff Heatmap (English)](docs/images/advanced-en.png)

---

## 用途・パターン別おすすめモード

| モード（日本語 / English） | Smart Auto | 主な特徴・推奨用途 |
|---|---|---|
| **おまかせ自動** (`Smart Auto`) | ON (目標 83) | 見た目を保ったまま JPEG / PNG / WebP を自動最適化。カラープロファイル (`iCCP`/`sRGB`) 維持 |
| **ブログ用** (`Blog / Web`) | ON (目標 78) | **WebP 変換・長辺 1600px・目標 ≤250 KB** で記事表示速度・LCP 改善に最適 |
| **X / SNS 用** (`X / Social`) | ON (目標 80) | **WebP/JPEG 自動・長辺 2048px・目標 ≤500 KB**。EXIF / GPS を全削除して高速共有 |
| **メール添付用** (`Email Attach`) | ON (目標 78) | **JPEG 変換・長辺 1600px・目標 ≤200 KB** でメール添付の容量制限を確実にクリア |
| **UI・スクショ** (`UI & Screenshots`) | ON (目標 88) | UI エッジ／文字保護を強め、スクリーンショットや図解の文字滲みを抑えて軽量化 |
| **写真アーカイブ** (`Photo Archive`) | ON (目標 89) | ほぼ無劣化基準で高画質を維持し、**EXIF + カラープロファイルをすべて保持** |
| **印刷・スキャン** (`Print & Scan`) | OFF (可逆) | 劣化ゼロの完全可逆最適化（PNG / TIFF Deflate）＋全メタデータ保持 |
| **とにかく最小容量** (`Smallest Size`) | ON (目標 74) | WebP 変換も含めて同一知覚品質で最小になるフォーマットを自動選択 |

---

## 対応フォーマットと圧縮エンジン

| フォーマット | 入力 | 出力 | 搭載エンジン・主な機能 |
|---|---|---|---|
| **PNG** | ○ | ○ | `quantizr` (MIT) 2〜256色減色 ＋ `oxipng` (MIT) ＋ Zopfli (Apache-2.0)、APNG 可逆フォールバック |
| **JPEG** | ○ | ○ | `mozjpeg` (IJG / Zlib / BSD-3-Clause) Trellis 量子化、プログレッシブ、4:2:0 / 4:2:2 / 4:4:4 |
| **WebP** | ○ | ○ | `webp` / `libwebp-sys` (MIT / BSD-3-Clause) 非可逆・可逆、Method 0〜6、RIFF `ICCP`/`EXIF` 保持、アニメーション保護 |
| **TIFF** | ○ | ○ | `tiff` (MIT) Deflate / LZW / PackBits / 無圧縮、マルチページ TIFF 保持、専用 RGBA プレビュー |
| **BMP / GIF** | ○ | 変換 | BMP → PNG、静止 GIF → PNG 最適化（アニメーション GIF は保護） |

※ 圧縮結果が元のファイルサイズ以上になった場合は、設定に応じて**元のファイルをそのまま維持**する安全フォールバックを備えています。

---

## 使い方

### 起動方法（インストール不要）

1. [Releases](../../releases) から `Oripix.exe`（`win-x64` 単一ファイル版）をダウンロード、または下記のビルド手順でビルドします。
2. `Oripix.exe` をダブルクリックして起動します（展開やインストールは不要です）。
   - 画像ファイルやフォルダを `Oripix.exe` アイコンへドラッグ＆ドロップするか、コマンドライン引数に渡して起動することもできます。
   - **Windows SmartScreen について**: 未署名のオープンソース単一実行ファイルのため、初回起動時に「Windows によって PC が保護されました」と表示される場合があります。内容をご確認のうえ「詳細情報」→「実行」で起動するか、以下の手順でソースからビルドしてください。

### 画像の追加・比較・出力

1. **画像を追加**: ウィンドウへ画像やフォルダをドラッグ＆ドロップ（サブフォルダ再帰対応）するか、ツールバーの「ファイル追加」「フォルダ追加」「貼り付け (`Ctrl+V`)」を使います。
2. **プレビューで確認**: リストから画像を選ぶと、リアルタイムに圧縮後の予測サイズ・削減率・SSIMULACRA2 視覚品質バッジを確認できます。
3. **3 種類の出力ルール**:
   - **元と同じフォルダ（接尾辞付き）**: 例 `photo_min.jpg`
   - **指定フォルダ**: サブフォルダ階層の維持に対応
   - **元ファイルを上書き**: Windows ごみ箱へ元ファイルを退避する安全オプション付き（デフォルト有効）
4. **設定の保存**: 前回のプリセット・出力設定・テーマ・言語設定は `%LOCALAPPDATA%\Oripix\settings.json` に自動保存されます。

### キーボードショートカット

| キー | 動作 |
|---|---|
| `Ctrl+K` | コマンドパレットを開く（英語 / 日本語検索） |
| `Ctrl+V` | クリップボードの画像・画像ファイルをキューへ貼り付け（即プレビュー） |
| `Ctrl+C` | プレビュー中の圧縮後画像をクリップボードへコピー（`CF_DIB`） |
| `Ctrl+P` | 比較プレビューの表示 / 非表示を切替 |
| `Space` (長押し) | プレビューで元画像を一時表示（フリッカー比較） |
| `F5` | バッチ圧縮を実行 |
| `Esc` | 実行中の圧縮をキャンセル / パレットを閉じる |
| `Delete` | 選択中のアイテムをキューから削除 |

---

## ビルド・テスト・監査・発行

**必要環境**:
- Rust (`stable-x86_64-pc-windows-msvc`, Edition 2024 対応)
- Visual Studio Build Tools（MSVC C++ ビルドツール＋Windows SDK）

```powershell
# Rust ワークスペース単体テスト（oripix-core + oripix-app）
cargo test --manifest-path native/Cargo.toml --locked

# Clippy 静的解析（警告ゼロチェック）
cargo clippy --manifest-path native/Cargo.toml --all-targets --locked -- -D warnings

# リリースビルド（出力先: native/target/release/Oripix.exe）
cargo build --manifest-path native/Cargo.toml --release --locked

# パーミッシブライセンス監査（CI / リリース前チェック）
pwsh -NoProfile -File scripts/check-licenses.ps1

# サードパーティライセンス一覧の再生成
pwsh -NoProfile -File scripts/generate-third-party-licenses.ps1

# win-x64 単一ファイル .exe + SHA256SUMS.txt 発行（出力先: artifacts/publish/win-x64/）
pwsh -NoProfile -File scripts/publish-win-x64.ps1
```

## ライセンス

[MIT License](LICENSE)

同梱されるすべてのサードパーティライブラリ（Rust クレート）のライセンス一覧は [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) を参照してください。
