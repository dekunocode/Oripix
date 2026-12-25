using System.Collections.Concurrent;
using System.ComponentModel;
using System.Globalization;
using System.Reflection;
using System.Text.Json;

namespace Oripix.Core.Localization;

public enum AppLanguage
{
    Auto = 0,
    Japanese = 1,
    English = 2,
    ChineseSimplified = 3,
    ChineseTraditional = 4,
    Thai = 5,
    Spanish = 6,
}

public sealed record LanguageOption(AppLanguage Language, string Label);

public sealed class AppStrings : INotifyPropertyChanged
{
    public static AppStrings Current { get; } = new();

    public static IReadOnlyList<AppLanguage> SupportedLanguages { get; } =
    [
        AppLanguage.Japanese,
        AppLanguage.English,
        AppLanguage.ChineseSimplified,
        AppLanguage.ChineseTraditional,
        AppLanguage.Thai,
        AppLanguage.Spanish,
    ];

    private static readonly ConcurrentDictionary<AppLanguage, IReadOnlyDictionary<string, string>> ResourceCache = new();
    private static readonly Assembly ResourceAssembly = typeof(AppStrings).Assembly;

    private AppLanguage _preference = AppLanguage.Auto;

    public event PropertyChangedEventHandler? PropertyChanged;
    public event EventHandler? LanguageChanged;

    public AppLanguage Preference => _preference;

    public AppLanguage ResolvedLanguage => ResolveLanguage(_preference, CultureInfo.CurrentUICulture);

    public CultureInfo ResolvedCulture => GetCulture(ResolvedLanguage);

    public bool IsEnglish => ResolvedLanguage == AppLanguage.English;

    public string FontFamilyName => GetFontFamilyName(ResolvedLanguage);

    public static AppLanguage ResolveLanguage(AppLanguage preference, CultureInfo? uiCulture)
    {
        if (preference != AppLanguage.Auto && Enum.IsDefined(preference))
        {
            return preference;
        }

        CultureInfo culture = uiCulture ?? CultureInfo.CurrentUICulture;
        string twoLetter = culture.TwoLetterISOLanguageName;

        if (string.Equals(twoLetter, "ja", StringComparison.OrdinalIgnoreCase))
        {
            return AppLanguage.Japanese;
        }

        if (string.Equals(twoLetter, "zh", StringComparison.OrdinalIgnoreCase))
        {
            string name = culture.Name;
            string parentName = culture.Parent?.Name ?? string.Empty;
            if (name.Contains("Hant", StringComparison.OrdinalIgnoreCase)
                || parentName.Contains("Hant", StringComparison.OrdinalIgnoreCase)
                || name.EndsWith("-TW", StringComparison.OrdinalIgnoreCase)
                || name.EndsWith("-HK", StringComparison.OrdinalIgnoreCase)
                || name.EndsWith("-MO", StringComparison.OrdinalIgnoreCase))
            {
                return AppLanguage.ChineseTraditional;
            }

            return AppLanguage.ChineseSimplified;
        }

        if (string.Equals(twoLetter, "th", StringComparison.OrdinalIgnoreCase))
        {
            return AppLanguage.Thai;
        }

        if (string.Equals(twoLetter, "es", StringComparison.OrdinalIgnoreCase))
        {
            return AppLanguage.Spanish;
        }

        return AppLanguage.English;
    }

    public static string GetLanguageCode(AppLanguage language) => language switch
    {
        AppLanguage.Japanese => "ja",
        AppLanguage.ChineseSimplified => "zh-Hans",
        AppLanguage.ChineseTraditional => "zh-Hant",
        AppLanguage.Thai => "th",
        AppLanguage.Spanish => "es",
        _ => "en",
    };

    public static CultureInfo GetCulture(AppLanguage language) => language switch
    {
        AppLanguage.Japanese => CultureInfo.GetCultureInfo("ja-JP"),
        AppLanguage.ChineseSimplified => CultureInfo.GetCultureInfo("zh-CN"),
        AppLanguage.ChineseTraditional => CultureInfo.GetCultureInfo("zh-TW"),
        AppLanguage.Thai => CultureInfo.GetCultureInfo("th-TH"),
        AppLanguage.Spanish => CultureInfo.GetCultureInfo("es-ES"),
        _ => CultureInfo.GetCultureInfo("en-US"),
    };

    public static string GetFontFamilyName(AppLanguage language) => language switch
    {
        AppLanguage.ChineseSimplified => "avares://Avalonia.Fonts.Inter/Assets#Inter, Microsoft YaHei UI, SimHei, Segoe UI",
        AppLanguage.ChineseTraditional => "avares://Avalonia.Fonts.Inter/Assets#Inter, Microsoft JhengHei UI, PMingLiU, Segoe UI",
        AppLanguage.Thai => "Leelawadee UI, avares://Avalonia.Fonts.Inter/Assets#Inter, Tahoma, Segoe UI",
        AppLanguage.Japanese => "avares://Avalonia.Fonts.Inter/Assets#Inter, Yu Gothic UI, Meiryo UI, Segoe UI",
        _ => "avares://Avalonia.Fonts.Inter/Assets#Inter, Segoe UI",
    };

    public IReadOnlyList<LanguageOption> BuildLanguageOptions() =>
    [
        new(AppLanguage.Auto, Get("language.auto")),
        new(AppLanguage.Japanese, "日本語"),
        new(AppLanguage.English, "English"),
        new(AppLanguage.ChineseSimplified, "简体中文"),
        new(AppLanguage.ChineseTraditional, "繁體中文"),
        new(AppLanguage.Thai, "ไทย"),
        new(AppLanguage.Spanish, "Español"),
    ];

    public static IReadOnlyDictionary<string, string> GetResourceMap(AppLanguage language)
    {
        AppLanguage normalized = language == AppLanguage.Auto || !Enum.IsDefined(language)
            ? AppLanguage.English
            : language;
        return ResourceCache.GetOrAdd(normalized, LoadResourceMap);
    }

    private static IReadOnlyDictionary<string, string> LoadResourceMap(AppLanguage language)
    {
        string code = GetLanguageCode(language);
        string resourceName = $"Oripix.Core.Localization.Resources.{code}.json";
        using Stream? stream = ResourceAssembly.GetManifestResourceStream(resourceName);
        if (stream is null)
        {
            throw new InvalidOperationException($"Embedded localization resource '{resourceName}' was not found.");
        }

        Dictionary<string, string>? parsed = JsonSerializer.Deserialize<Dictionary<string, string>>(stream);
        if (parsed is null)
        {
            throw new InvalidOperationException($"Failed to parse localization resource '{resourceName}'.");
        }

        return parsed;
    }

    public void SetLanguage(AppLanguage language)
    {
        _preference = Enum.IsDefined(language) ? language : AppLanguage.Auto;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
        LanguageChanged?.Invoke(this, EventArgs.Empty);
    }

    public string Get(string key) => Get(ResolvedLanguage, key);

    public string Get(AppLanguage language, string key)
    {
        IReadOnlyDictionary<string, string> map = GetResourceMap(language);
        if (map.TryGetValue(key, out string? value) && !string.IsNullOrEmpty(value))
        {
            return value;
        }

        if (language != AppLanguage.English)
        {
            IReadOnlyDictionary<string, string> fallback = GetResourceMap(AppLanguage.English);
            if (fallback.TryGetValue(key, out string? enValue) && !string.IsNullOrEmpty(enValue))
            {
                return enValue;
            }
        }

        return key;
    }

    public string Format(string key, params object?[] args) =>
        string.Format(CultureInfo.InvariantCulture, Get(key), args);

    // Window & Top Toolbar
    public string WindowTitle => Get("window.title");
    public string AddFilesButton => Get("toolbar.add_files");
    public string AddFoldersButton => Get("toolbar.add_folders");
    public string PasteButton => Get("toolbar.paste");
    public string PasteButtonTooltip => Get("toolbar.paste_tooltip");
    public string PreviewToggleButton => Get("toolbar.preview");
    public string PreviewToggleTooltip => Get("toolbar.preview_tooltip");
    public string SettingsButton => Get("toolbar.settings");
    public string SettingsButtonTooltip => Get("toolbar.settings_tooltip");
    public string SettingsFlyoutTitle => Get("toolbar.settings_title");
    public string LanguageLabel => Get("toolbar.language");
    public string ParallelismLabel => Get("toolbar.parallelism");

    // Queue Toolbar & Empty Drop Zone
    public string FilterLabel => Get("queue.filter_label");
    public string ClearCompletedButton => Get("queue.clear_completed");
    public string ClearAllButton => Get("queue.clear_all");
    public string DropTitle => Get("queue.drop_title");
    public string DropSubtitle => Get("queue.drop_subtitle");
    public string SelectImagesButton => Get("queue.select_images");
    public string SelectFoldersButton => Get("queue.select_folders");
    public string DropOverlayText => Get("queue.drop_overlay");

    // Batch Summary & Queue Item Actions
    public string OpenBatchOutputFolderButton => Get("queue.open_output_folder");
    public string OpenOutputItemButton => Get("queue.open_item");

    // Preview Toolbar & Suggestion Chip
    public string HoldOriginalButton => Get("preview.hold_original");
    public string HoldOriginalTooltip => Get("preview.hold_original_tooltip");
    public string CopyButton => Get("preview.copy");
    public string CopyTooltip => Get("preview.copy_tooltip");
    public string ZoomFitButton => Get("preview.zoom_fit");
    public string TryWebPButton => Get("preview.try_webp");

    // Right Panel: Mode Switcher & Simple Mode
    public string SimpleModeButton => Get("panel.simple_mode");
    public string AdvancedModeButton => Get("panel.advanced_mode");
    public string ScenarioModesTitle => Get("panel.scenario_modes");
    public string CustomBadgeText => Get("panel.custom_badge");
    public string SmartTierTitle => Get("panel.smart_tier_title");
    public string TierNearLossless => Get("panel.tier_near_lossless");
    public string TierRecommended => Get("panel.tier_recommended");
    public string TierCompact => Get("panel.tier_compact");
    public string LosslessModeNotice => Get("panel.lossless_notice");
    public string OutputFormatLabelShort => Get("panel.output_format_short");

    // Right Panel: Advanced Mode
    public string BasePresetTitle => Get("panel.base_preset");
    public string SmartAutoCheckbox => Get("panel.smart_auto_checkbox");
    public string TargetQualityLabel => Get("panel.target_quality");
    public string TextGuardLabel => Get("panel.text_guard");
    public string OutputFormatTitle => Get("panel.output_format");

    // Format Tabs
    public string PngLossyCheckbox => Get("format.png_lossy");
    public string MaxColorsLabel => Get("format.max_colors");
    public string DitheringLabel => Get("format.dithering");
    public string OxipngLevelLabel => Get("format.oxipng_level");
    public string ZopfliCheckbox => Get("format.zopfli");
    public string JpegQualityLabel => Get("format.jpeg_quality");
    public string ChromaSubsamplingLabel => Get("format.chroma_subsampling");
    public string JpegProgressiveCheckbox => Get("format.jpeg_progressive");
    public string WebPLosslessCheckbox => Get("format.webp_lossless");
    public string WebPQualityLabel => Get("format.webp_quality");
    public string WebPMethodLabel => Get("format.webp_method");
    public string TiffCompressionLabel => Get("format.tiff_compression");
    public string TiffHintText => Get("format.tiff_hint");

    // Metadata & Output Rules
    public string MetadataTitle => Get("metadata.title");
    public string KeepOriginalIfLargerCheckbox => Get("metadata.keep_if_larger");
    public string PreserveTimestampsCheckbox => Get("metadata.preserve_timestamps");
    public string OutputRulesTitle => Get("output.title");
    public string OutputSuffixLabel => Get("output.suffix_label");
    public string OutputFolderLabel => Get("output.folder_label");
    public string OutputFolderPlaceholder => Get("output.folder_placeholder");
    public string BrowseButton => Get("output.browse");
    public string PreserveFolderStructureCheckbox => Get("output.preserve_structure");
    public string BackupRecycleBinCheckbox => Get("output.backup_recycle_bin");
    public string OverwriteSkipNotice => Get("output.overwrite_skip_notice");

    // Bottom Bar
    public string CancelButton => Get("bottom.cancel");
    public string StartCompressionButton => Get("bottom.start_compression");
    public string StartCompressionTooltip => Get("bottom.start_compression_tooltip");

    // Queue Context Menu & Secondary Actions
    public string RecompressAllButton => Get("queue.recompress_all");
    public string RecompressAllTooltip => Get("queue.recompress_all_tooltip");
    public string ContextOpenOriginal => Get("queue.ctx.open_original");
    public string ContextOpenOutput => Get("queue.ctx.open_output");
    public string ContextRecompressItem => Get("queue.ctx.recompress_item");
    public string ContextRecompressAll => Get("queue.ctx.recompress_all");
    public string ContextCopyPath => Get("queue.ctx.copy_path");
    public string ContextRemoveItem => Get("queue.ctx.remove_item");

    // Accessibility & Tooltips
    public string DismissBannerTooltip => Get("a11y.dismiss_banner");
    public string RemoveItemTooltip => Get("a11y.remove_item");
    public string DismissSuggestionTooltip => Get("a11y.dismiss_suggestion");
    public string OpenOutputTooltip => Get("a11y.open_output");
    public string PreviewCanvasA11yName => Get("a11y.preview_canvas");
    public string SplitPreviewResizeA11yName => Get("a11y.split_preview_resize");
    public string SplitPanelResizeA11yName => Get("a11y.split_panel_resize");

    // Updates
    public string UpdateSectionTitle => Get("update.section_title");
    public string UpdateAutoCheckCheckbox => Get("update.auto_check_checkbox");
    public string UpdateCheckNowButton => Get("update.check_now_button");
}
