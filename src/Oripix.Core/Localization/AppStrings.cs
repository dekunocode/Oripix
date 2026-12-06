using System.ComponentModel;
using System.Globalization;

namespace Oripix.Core.Localization;

public enum AppLanguage
{
    Auto = 0,
    Japanese = 1,
    English = 2,
}

public sealed class AppStrings : INotifyPropertyChanged
{
    public static AppStrings Current { get; } = new();

    private AppLanguage _preference = AppLanguage.Auto;

    public event PropertyChangedEventHandler? PropertyChanged;
    public event EventHandler? LanguageChanged;

    public AppLanguage Preference => _preference;

    public bool IsEnglish => _preference switch
    {
        AppLanguage.English => true,
        AppLanguage.Japanese => false,
        _ => !string.Equals(
            CultureInfo.CurrentUICulture.TwoLetterISOLanguageName,
            "ja",
            StringComparison.OrdinalIgnoreCase),
    };

    public void SetLanguage(AppLanguage language)
    {
        _preference = language;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
        LanguageChanged?.Invoke(this, EventArgs.Empty);
    }

    public string T(string ja, string en) => IsEnglish ? en : ja;

    public string F(string jaFormat, string enFormat, params object?[] args) =>
        string.Format(CultureInfo.CurrentCulture, IsEnglish ? enFormat : jaFormat, args);

    // Window & Top Toolbar
    public string WindowTitle => T("Oripix — 画像圧縮", "Oripix — Image Compressor");
    public string AddFilesButton => T("ファイル追加", "Add Files");
    public string AddFoldersButton => T("フォルダ追加", "Add Folders");
    public string PasteButton => T("貼り付け", "Paste");
    public string PasteButtonTooltip => T("クリップボードから貼り付け (Ctrl+V)", "Paste from clipboard (Ctrl+V)");
    public string PreviewToggleButton => T("プレビュー", "Preview");
    public string PreviewToggleTooltip => T("比較プレビューパネルの表示/非表示 (Ctrl+P)", "Show/hide comparison preview (Ctrl+P)");
    public string SettingsButton => T("⚙ 設定", "⚙ Settings");
    public string SettingsButtonTooltip => T("言語・並列スレッド数・エンジン情報", "Language, threads, and engine info");
    public string SettingsFlyoutTitle => T("動作設定", "Preferences");
    public string LanguageLabel => T("言語 / Language", "Language / 言語");
    public string ParallelismLabel => T("並列処理スレッド数", "Worker Threads");

    // Queue Toolbar & Empty Drop Zone
    public string FilterLabel => T("表示:", "Show:");
    public string ClearCompletedButton => T("完了を消去", "Clear Done");
    public string ClearAllButton => T("クリア", "Clear All");
    public string DropTitle => T("PNG / JPEG / WebP / TIFF / BMP / GIF をここにドラッグ＆ドロップ", "Drag & drop PNG / JPEG / WebP / TIFF / BMP / GIF here");
    public string DropSubtitle => T("サブフォルダの再帰探索・フォーマット変換・Ctrl+V 貼り付けに対応", "Supports recursive folders, format conversion, and Ctrl+V paste");
    public string SelectImagesButton => T("画像を選択", "Select Images");
    public string SelectFoldersButton => T("フォルダを選択", "Select Folders");
    public string DropOverlayText => T("ドロップしてキューに追加", "Drop to add to queue");

    // Batch Summary & Queue Item Actions
    public string OpenBatchOutputFolderButton => T("出力フォルダを開く", "Open Output Folder");
    public string OpenOutputItemButton => T("開く", "Open");

    // Preview Toolbar & Suggestion Chip
    public string HoldOriginalButton => T("元画像", "Original");
    public string HoldOriginalTooltip => T("押下中・Space 長押しで元画像を表示", "Hold click or Space key to view original");
    public string CopyButton => T("コピー", "Copy");
    public string CopyTooltip => T("圧縮後の画像をクリップボードにコピー (Ctrl+C)", "Copy compressed image to clipboard (Ctrl+C)");
    public string TryWebPButton => T("WebP で試す", "Try WebP");

    // Right Panel: Mode Switcher & Simple Mode
    public string SimpleModeButton => T("かんたん", "Simple");
    public string AdvancedModeButton => T("詳細設定", "Advanced");
    public string ScenarioModesTitle => T("用途・おすすめモード", "Recommended Scenarios");
    public string CustomBadgeText => T("カスタム中", "Custom");
    public string SmartTierTitle => T("画質と軽さ（自動最適化）", "Quality & Size (Auto)");
    public string TierNearLossless => T("ほぼ無劣化", "Max Quality");
    public string TierRecommended => T("おすすめ", "Balanced");
    public string TierCompact => T("軽量", "Compact");
    public string LosslessModeNotice => T("完全可逆（劣化ゼロ）で元データを保持して圧縮します。", "Compresses with true lossless quality (zero degradation).");
    public string OutputFormatLabelShort => T("出力形式", "Format");

    // Right Panel: Advanced Mode
    public string BasePresetTitle => T("ベースプリセット", "Base Preset");
    public string SmartAutoCheckbox => T("知覚品質ベース自動最適化 (SSIMULACRA2)", "Perceptual Auto-Optimization (SSIMULACRA2)");
    public string TargetQualityLabel => T("目標知覚品質", "Target Perceptual Quality");
    public string TextGuardLabel => T("文字・UI エッジ保護", "Text / UI Edge Guard");
    public string OutputFormatTitle => T("出力フォーマット", "Output Format");

    // Format Tabs
    public string PngLossyCheckbox => T("非可逆減色を有効（quantizr + oxipng）", "Enable lossy quantization (quantizr + oxipng)");
    public string MaxColorsLabel => T("最大色数", "Max Colors");
    public string DitheringLabel => T("ディザ強度", "Dithering");
    public string OxipngLevelLabel => T("OxiPNG 最適化レベル", "OxiPNG Level");
    public string ZopfliCheckbox => T("Zopfli 超高圧縮（低速・さらに削減）", "Zopfli ultra compression (slower)");
    public string JpegQualityLabel => T("JPEG 品質（MozJPEG）", "JPEG Quality (MozJPEG)");
    public string ChromaSubsamplingLabel => T("クロマサブサンプリング", "Chroma Subsampling");
    public string JpegProgressiveCheckbox => T("プログレッシブ JPEG（スキャン最適化）", "Progressive JPEG (scan optimization)");
    public string WebPLosslessCheckbox => T("WebP 可逆圧縮（Lossless）", "WebP Lossless");
    public string WebPQualityLabel => T("WebP 品質", "WebP Quality");
    public string WebPMethodLabel => T("圧縮探索 Effort (Method)", "Compression Effort (Method)");
    public string TiffCompressionLabel => T("TIFF 圧縮方式（マルチページ対応）", "TIFF Compression (multi-page)");
    public string TiffHintText => T("※ Deflate / LZW は水平予測 (Predictor) を併用して可逆圧縮率を高めます。", "* Deflate / LZW uses horizontal predictor for tighter lossless compression.");

    // Metadata & Output Rules
    public string MetadataTitle => T("メタデータ・保護設定", "Metadata & Protection");
    public string KeepOriginalIfLargerCheckbox => T("同形式圧縮時に膨張したら元を維持", "Keep original if same-format output grows");
    public string PreserveTimestampsCheckbox => T("出力ファイルの更新日時を維持", "Preserve original modified timestamp");
    public string OutputRulesTitle => T("出力先ルール", "Output Destination");
    public string OutputSuffixLabel => T("ファイル名接尾辞", "Filename Suffix");
    public string OutputFolderLabel => T("出力先フォルダ", "Output Folder");
    public string OutputFolderPlaceholder => T("出力先パスを選択...", "Select output folder...");
    public string BrowseButton => T("参照...", "Browse...");
    public string PreserveFolderStructureCheckbox => T("フォルダの階層構造を維持", "Preserve folder hierarchy");
    public string BackupRecycleBinCheckbox => T("上書き前に元ファイルをごみ箱へ退避", "Move original to Recycle Bin before overwrite");
    public string OverwriteSkipNotice => T("※ 元サイズ以上のファイルは上書きしません。", "* Files that do not shrink will not be overwritten.");

    // Bottom Bar
    public string CancelButton => T("キャンセル (Esc)", "Cancel (Esc)");
    public string StartCompressionButton => T("すべて圧縮 (F5)", "Compress All (F5)");
}
