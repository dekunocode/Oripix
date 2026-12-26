# deku-ux-kit 標準仕様書（全 8 アプリ共通 UX 基盤）

`deku-ux-kit` は、deku 系 Windows ネイティブデスクトップアプリ（Rust + GPUI 0.3.0）全 8 製品で共通の操作感と初回 3 秒の体験品質をそろえるための、**追加クレート不要・コピペ横展開可能**な独立モジュール群の標準仕様です。

- **先行リファレンス実装**: `Oripix` (`native/oripix-app/`)
- **横展開対象（残り 7 アプリ）**: `PageForge` / `SlimVid` / `SlimRec` / `BoardDesk` / `WireBench` / `KasaneDiff` / `KiriOCR`

---

## 1. 設計原則（全アプリ共通ガードレール）

1. **追加クレートゼロ (`Cargo.lock` 維持)**
   - SendTo の `.lnk` 作成は Windows 標準 `ole32.dll` の COM（`IShellLinkW` + `IPersistFile`）を直接呼び出すため、`windows` クレートのバージョン差異や feature 不一致を気にせず全 8 アプリへそのままコピペ可能。
2. **GPUI 0.3.0 クラッシュ防止・UI 規約 (`gpui-windows-dev` 準拠)**
   - オーバーレイ（コマンドパレット・設定・ドロップダウン等）の `.absolute().inset_0()` には必ず **`.occlude()`** を付与する。
   - `.overflow_y_scroll()` を使うコンテナは **`.id(...)` を先に呼ぶ**。
   - ファイル／フォルダ選択は必ず `rfd::AsyncFileDialog` を使用し、同期モーダルによる `0xc0000409`（`RefCell` 再入）を防止する。
   - 検索欄の `Enter` / `Esc` は日本語 IME コンポジション（`marked_range.is_some()`）をガードする。
   - トースト通知はツールバー直下のインライン通知バー（および設定モーダル内ステータス行）として表示し、入力欄やプレビューバッジへ重ならないレイアウトとする。
3. **隔離 QA フレンドリー**
   - SendTo は `APPDATA` 環境変数（`%APPDATA%\Microsoft\Windows\SendTo`）を参照し、さらに任意ディレクトリ指定可能な `is_registered_in` / `register_in` / `unregister_in` を公開する。
   - 隔離 QA 実行時に `APPDATA=<scratch>\AppData\Roaming` を渡すだけで、開発マシンの実 SendTo フォルダを一切汚さずテストできる。

---

## 2. コンポーネント仕様とコピペ導入手順

### 2.1 エクスプローラー「送る（SendTo）」ワンクリック登録/解除 (`src/sendto.rs`)

- **参照元**: `native/oripix-app/src/sendto.rs`
- **機能**: `%APPDATA%\Microsoft\Windows\SendTo\<APP_NAME>.lnk` へ `std::env::current_exe()` のショートカットを作成・存在確認・削除。
- **COM 安全性**:
  - `ComGuard`: `CoInitializeEx(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)` を呼び、`S_OK` / `S_FALSE` のときのみ `Drop` で `CoUninitialize()` を実行。既に別アパートメントで初期化済みのスレッド（`RPC_E_CHANGED_MODE`）も安全に継続。
  - `ComObject<V>`: `IShellLinkW` / `IPersistFile` の raw ポインタを RAII でラップし、全リターン経路で確実に `IUnknown::Release()`。
  - `\\?\` 拡張パス接頭辞を除去してから `SetPath` / `SetWorkingDirectory` / `SetIconLocation` へ渡す。

#### 公開 API（全アプリ統一）

```rust
pub fn default_sendto_dir() -> Result<PathBuf, String>;
pub fn shortcut_path_in(dir: &Path) -> PathBuf;
pub fn is_registered() -> bool;
pub fn register() -> Result<PathBuf, String>;
pub fn unregister() -> Result<bool, String>;

// ユニットテスト・隔離 QA 用
pub fn is_registered_in(dir: &Path) -> bool;
pub fn register_in(dir: &Path) -> Result<PathBuf, String>;
pub fn unregister_in(dir: &Path) -> Result<bool, String>;
```

#### コピペ手順（所要 2 分）

1. `native/oripix-app/src/sendto.rs` を対象アプリの `src/sendto.rs` へコピーし、`main.rs` に `mod sendto;` を追加。
2. ファイル先頭の 2 定数のみ書き換える：
   ```rust
   pub const APP_NAME: &str = "<アプリ名>";
   pub const APP_DESCRIPTION: &str = "<アプリ説明>";
   ```
3. アプリの `main()` が CLI 引数（`std::env::args_os().skip(1)`）でファイル／フォルダを受け取れることを確認。
4. 設定モーダルおよび `Ctrl+K` パレットに 1 クリック登録／解除トグルを接続し、結果と状態をトースト通知で表示する。

---

### 2.2 コマンドパレット (`Ctrl+K`) (`src/ui/command_palette.rs`)

- **参照元**: `native/oripix-app/src/ui/command_palette.rs`
- **機能**:
  - `.occlude()` 付き GPUI 0.3.0 モーダルオーバーレイ。
  - `Ctrl+K` またはツールバー右端のコンパクトな `>_` アイコンで開閉、`Esc` または背景クリックで閉じる。
  - マルチトークン AND インクリメンタル検索（日本語ラベル・英語キーワード・ショートカット文字列すべてに対応、タイトル前方一致優先ランキング）。
  - `↑` / `↓` でラップアラウンド選択、`Enter` で実行（IME 変換中ガード付き）、マウスホバーでハイライト同期＋クリック実行。

#### 公開 API（全アプリ統一）

```rust
pub fn register_key_bindings(cx: &mut App); // "CommandPalette" コンテキストの up / down
pub struct PaletteItem<A: Clone + 'static> { ... }
pub struct PaletteLabels { ... }
pub struct CommandPaletteState { ... }
pub fn filter_items<A: Clone + 'static>(items: &[PaletteItem<A>], query: &str) -> Vec<usize>;
pub fn render_command_palette<V, A>(...) -> Option<impl IntoElement>;
pub fn keycap(label: &str, t: Theme) -> impl IntoElement;
```

#### コピペ手順（所要 5 分）

1. `src/ui/command_palette.rs` をコピーし、`src/ui/mod.rs` に `pub mod command_palette;` を追加。
2. `main.rs` のアプリ起動時に `command_palette::register_key_bindings(cx);` を追加。
3. ルート View のキーバインドに `ctrl-k`（`ToggleCommandPalette`）と `ctrl-o`（`OpenFiles` 相当）を登録。
4. ルート View に `palette: CommandPaletteState` を持たせ、`cx.subscribe_in(&palette.input, window, ...)` で `Changed`（選択インデックスを `0` にリセット）、`Submit`（選択中アクション実行）、`Escape`（パレットを閉じてルートへフォーカス復帰）を接続。
5. アプリ固有の `enum PaletteAction` と `build_palette_items(&self)` を定義し、**最低限以下の共通カテゴリ**を網羅する：
   - ファイル／プロジェクトを開く
   - サンプルで試す
   - 主処理実行（圧縮・変換・結合・比較・OCR 等）
   - ビュー／比較モード切替
   - Dark / Light テーマ切替
   - 言語切替
   - SendTo 登録 / 解除（ファイル受信型アプリの場合）
   - 更新確認・設定・クリア
6. ルート `render()` の最上位オーバーレイ群に `render_command_palette(...)` を追加（トースト通知はその直後、ネイティブダイアログシールドの直前）。

---

### 2.3 初回起動 3 秒「ゼロ学習」オンボーディング（空状態インタラクティブ案内）

- **参照元**: `native/oripix-app/src/sample_image.rs` + `app_view.rs` の空状態セクション
- **要件**:
  - 初期状態（ファイル未読込）のドロップゾーンに、ドラッグ＆ドロップ案内とファイル選択ボタンに加えて：
    1. **「サンプルで試す」ワンクリックのアクセントボタン**：コードで `%TEMP%\<AppName>\sample-demo.*` を動的生成（同梱アセット不要）し、1 クリックでアプリの看板機能を体験できる状態にする。
    2. **主要ショートカット 3 個のキーキャップ表示**（例：`Ctrl+O` 開く / `Ctrl+K` コマンド / `F5` 実行）。
  - デフォルトウィンドウサイズ・最小ウィンドウサイズの両方で垂直オーバーフローしない高さ（目安 130px 以内）に収める。
- **ローカライズ（全言語統一キー体系）**:
  - `toolbar.palette_tooltip`
  - `sendto.*` (`section_title`, `status_registered`, `status_not_registered`, `btn_register`, `btn_unregister`, `toast_registered`, `toast_unregistered`, `toast_failed`)
  - `palette.*` (`placeholder`, `empty`, `hint_navigate`, `hint_run`, `hint_close`, `cmd.*`)
  - `onboarding.*` (`try_sample`, `try_sample_tooltip`, `sample_loaded`, `sample_failed`, `shortcut_*`)

---

## 3. 全 8 アプリ横展開マトリクス

| アプリ | 状態 | SendTo 連携 | 空状態ワンクリックサンプル案（動的生成） | 主要ショートカット 3 個 | 固有パレットコマンド例 |
|---|---|---|---|---|---|
| **Oripix** | **実装済 (基準)** | 画像・フォルダ受信 | 960×600 夕景＋UI カード＋文字ディテール PNG（SSIMULACRA2・スプリット比較） | `Ctrl+O` / `Ctrl+K` / `F5` | 比較モード切替・一括圧縮・サンプル試用 |
| **PageForge** | 横展開予定 | PDF・画像受信 | 3 ページ構成の軽量サンプル PDF（結合・並び替え・分割体験） | `Ctrl+O` / `Ctrl+K` / `Ctrl+S` | ページ回転・抽出・PDF 書き出し |
| **SlimVid** | 横展開予定 | 動画ファイル受信 | FFmpeg `testsrc2` 3 秒ミニ MP4（プロファイル比較・圧縮体験） | `Ctrl+O` / `Ctrl+K` / `F5` | エンコード開始・プリセット切替・出力先を開く |
| **SlimRec** | 横展開予定 | 任意（録画フォルダ起動等） | 範囲指定プレビュー起動ガイド／2 秒テスト録画 | `Ctrl+K` / 録画ホットキー / `Esc` | 録画開始/停止・領域選択・保存フォルダを開く |
| **BoardDesk** | 横展開予定 | 画像・ドキュメント受信 | サンプルボード（付箋＋カード＋接続線テンプレート） | `Ctrl+N` / `Ctrl+K` / `Ctrl+S` | 新規ボード・エクスポート・ズームリセット |
| **WireBench** | 横展開予定 | `.kicad_sch`/回路ファイル受信 | サンプル RC フィルタ／分圧回路プロジェクト | `Ctrl+O` / `Ctrl+K` / `F5` | シミュレーション実行・プローブ追加・PNG 出力 |
| **KasaneDiff** | 横展開予定 | 2 ファイル／画像受信 | 意図的に 3 箇所差分を入れた Before/After ペア画像 | `Ctrl+O` / `Ctrl+K` / `Space` | 差分表示切替（重ね/並べて/ヒートマップ）・ハイライト |
| **KiriOCR** | 横展開予定 | 画像・PDF 受信 | 日本語＋英語＋数値表を含む高精細サンプル PNG | `Ctrl+O` / `Ctrl+K` / `Ctrl+C` | OCR 実行・範囲キャプチャ・結果コピー |

---

## 4. 横展開チェックリスト（各アプリ PR / コミット前必須ゲート）

- [ ] `src/sendto.rs` をコピーし、`APP_NAME` / `APP_DESCRIPTION` を更新した
- [ ] `src/ui/command_palette.rs` をコピーし、`Ctrl+K`・ツールバー `>_` ボタン・`↑↓`/`Enter`/`Esc`/ホバー/クリックを接続した
- [ ] 空状態に「サンプルで試す」ワンクリックボタン（コード動的生成・重い同梱アセットなし）と主要ショートカット 3 個のキーキャップを追加した
- [ ] 対応する全ロケール JSON に自然な翻訳を追加し、キー完全一致テストが通る
- [ ] `cargo test --locked` 全パス（`sendto` 一時ディレクトリ `.lnk` 作成/確認/削除テスト・`command_palette` フィルタテスト・サンプル生成テスト含む）
- [ ] `cargo clippy --all-targets -- -D warnings` 警告 0 件
- [ ] `cargo build --release --locked` 成功 + `verify-version-info.ps1` で `VERSION_INFO_OK`
- [ ] `ponytail-review` で Must-Fix 0 件
- [ ] 隔離 `APPDATA` 環境で `windows-app-qa` 実施（空状態 → サンプル試用 → `Ctrl+K` 開閉/検索/実行 → SendTo 登録/解除 → Dark/Light・JA/EN 切替 → スクショ目視 + `decide_tool.py ui-qa` 0 欠陥 + Event ID 1000 = 0 + 残留プロセス 0）
