using System.Collections.ObjectModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Oripix.App.Controls;
using Oripix.App.Services;
using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Services;

namespace Oripix.App.ViewModels;

public enum QueueFilterKind
{
    All = 0,
    Pending = 1,
    Succeeded = 2,
    Fallback = 3,
    Error = 4,
}

public sealed record ParallelismOption(string Label, int Degree);

public sealed partial class PresetCardViewModel : ObservableObject
{
    public PresetCardViewModel(CompressionPresetDefinition definition)
    {
        Definition = definition;
    }

    public CompressionPresetDefinition Definition { get; }
    public string DisplayName => Definition.DisplayName;
    public string ShortBadge => Definition.ShortBadge;

    [ObservableProperty]
    private bool _isSelected;

    public void RefreshLocalization()
    {
        OnPropertyChanged(nameof(DisplayName));
        OnPropertyChanged(nameof(ShortBadge));
    }
}

public partial class MainWindowViewModel : ObservableObject, IDisposable
{
    private readonly IPlatformInteractionService? _platform;
    private readonly BatchCompressionService _batchService;
    private readonly Action<Action> _dispatchToUi;
    private readonly string? _settingsPath;
    private readonly Dictionary<string, QueueItemViewModel> _itemLookup = new(StringComparer.OrdinalIgnoreCase);

    private CancellationTokenSource? _batchCts;
    private CancellationTokenSource? _previewCts;
    private CancellationTokenSource _thumbCts = new();
    private readonly SemaphoreSlim _thumbGate = new(4, 4);
    private bool _applyingPreset;
    private bool _refreshingLocalization;
    private bool _updatingFilters;
    private bool _isInitializing = true;
    private int _completedCount;
    private int _batchTotalCount;
    private (int ProcessedCount, long OrigSum, long OutSum, TimeSpan Elapsed, int ErrorCount, int CompletedCount, int TotalCount)? _lastBatchStats;

    private string? _cachedSourcePath;
    private byte[]? _cachedSourceBytes;
    private byte[]? _lastPreviewBytes;
    private NativeImageFormat _lastPreviewFormat = NativeImageFormat.Auto;
    private string? _lastPreviewSourcePath;
    private string? _lastBatchOpenTarget;
    private long _previewSequence;
    private bool _disposed;

    public ObservableCollection<QueueItemViewModel> Items { get; } = [];
    public ObservableCollection<QueueItemViewModel> FilteredItems { get; } = [];

    public AppStrings Loc => AppStrings.Current;

    public IReadOnlyList<string> LanguageOptions { get; } =
    [
        "自動 (Auto)",
        "日本語",
        "English",
    ];

    public IReadOnlyList<CompressionPresetDefinition> Presets => CompressionPresetDefinition.All;

    public IReadOnlyList<PresetCardViewModel> PresetCards { get; } =
        CompressionPresetDefinition.Selectable.Select(d => new PresetCardViewModel(d)).ToList();

    public IReadOnlyList<ParallelismOption> ParallelismOptions { get; private set; } = BuildParallelismOptions();

    public IReadOnlyList<string> TextGuardLabels { get; private set; } = BuildTextGuardLabels();

    public IReadOnlyList<string> OutputFormatLabels { get; private set; } = BuildOutputFormatLabels();

    public IReadOnlyList<string> JpegSubsamplingLabels { get; private set; } = BuildJpegSubsamplingLabels();

    public IReadOnlyList<string> TiffCompressionLabels { get; private set; } = BuildTiffCompressionLabels();

    public IReadOnlyList<string> MetadataPolicyLabels { get; private set; } = BuildMetadataPolicyLabels();

    public IReadOnlyList<string> OutputModeLabels { get; private set; } = BuildOutputModeLabels();

    public IReadOnlyList<string> PreviewViewModeLabels { get; private set; } = BuildPreviewViewModeLabels();

    public IReadOnlyList<string> PreviewBackdropLabels { get; private set; } = BuildPreviewBackdropLabels();

    [ObservableProperty]
    private QueueItemViewModel? _selectedItem;

    [ObservableProperty]
    private int _selectedLanguageIndex;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsCustomPreset))]
    [NotifyPropertyChangedFor(nameof(SelectedPresetDisplayName))]
    private CompressionPresetDefinition _selectedPreset = CompressionPresetDefinition.SmartAuto;

    [ObservableProperty]
    private string _presetDescription = CompressionPresetDefinition.SmartAuto.Description;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsSimpleMode))]
    private bool _isAdvancedMode;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsManualLossyEditable))]
    [NotifyPropertyChangedFor(nameof(SmartModeHintText))]
    private bool _smartEnabled = CompressionPresetDefinition.SmartAuto.SmartEnabled;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(TargetSsim2Label))]
    [NotifyPropertyChangedFor(nameof(TargetSsim2ShortLabel))]
    [NotifyPropertyChangedFor(nameof(IsTierNearLossless))]
    [NotifyPropertyChangedFor(nameof(IsTierRecommended))]
    [NotifyPropertyChangedFor(nameof(IsTierCompact))]
    private double _targetSsim2 = CompressionPresetDefinition.SmartAuto.TargetSsim2;

    [ObservableProperty]
    private int _selectedTextGuardIndex = (int)CompressionPresetDefinition.SmartAuto.TextGuard;

    [ObservableProperty]
    private int _selectedOutputFormatIndex = CompressionPresetDefinition.SmartAuto.OutputFormatIndex;

    [ObservableProperty]
    private int _selectedSettingsTabIndex;

    // PNG
    [ObservableProperty]
    private bool _lossyEnabled = CompressionPresetDefinition.SmartAuto.LossyEnabled;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(MaxColorsLabel))]
    private double _maxColors = CompressionPresetDefinition.SmartAuto.MaxColors;

    [ObservableProperty]
    private double _ditheringPercent = CompressionPresetDefinition.SmartAuto.DitheringLevel * 100.0;

    [ObservableProperty]
    private double _optimizationLevel = CompressionPresetDefinition.SmartAuto.OptimizationLevel;

    [ObservableProperty]
    private bool _zopfliEnabled = CompressionPresetDefinition.SmartAuto.ZopfliEnabled;

    // JPEG
    [ObservableProperty]
    private double _jpegQuality = CompressionPresetDefinition.SmartAuto.JpegQuality;

    [ObservableProperty]
    private bool _jpegProgressive = CompressionPresetDefinition.SmartAuto.JpegProgressive;

    [ObservableProperty]
    private int _selectedJpegSubsamplingIndex = CompressionPresetDefinition.SmartAuto.JpegChromaSubsampling;

    // WebP
    [ObservableProperty]
    private bool _webPLossless = CompressionPresetDefinition.SmartAuto.WebPLossless;

    [ObservableProperty]
    private double _webPQuality = CompressionPresetDefinition.SmartAuto.WebPQuality;

    [ObservableProperty]
    private double _webPMethod = CompressionPresetDefinition.SmartAuto.WebPMethod;

    // TIFF
    [ObservableProperty]
    private int _selectedTiffCompressionIndex = CompressionPresetDefinition.SmartAuto.TiffCompression;

    // Metadata & Output
    [ObservableProperty]
    private int _selectedMetadataPolicyIndex;

    [ObservableProperty]
    private bool _keepOriginalIfLarger = true;

    [ObservableProperty]
    private bool _preserveTimestamps = true;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsSameFolderMode))]
    [NotifyPropertyChangedFor(nameof(IsOutputFolderMode))]
    [NotifyPropertyChangedFor(nameof(IsOverwriteMode))]
    private int _selectedOutputModeIndex;

    [ObservableProperty]
    private string _outputSuffix = "_min";

    [ObservableProperty]
    private string _outputDirectory = string.Empty;

    [ObservableProperty]
    private bool _preserveFolderStructure = true;

    [ObservableProperty]
    private bool _backupToRecycleBin = true;

    [ObservableProperty]
    private ParallelismOption _selectedParallelism;

    [ObservableProperty]
    private int _selectedFilterIndex;

    public IReadOnlyList<string> FilterLabels { get; private set; } =
    [
        "すべて",
        "待機・処理中",
        "圧縮完了",
        "元を維持",
        "エラー・中断",
    ];

    [ObservableProperty]
    private bool _isBatchSummaryVisible;

    [ObservableProperty]
    private string _batchSummaryHeadline = string.Empty;

    [ObservableProperty]
    private string _batchSummaryDetail = string.Empty;

    [ObservableProperty]
    private bool _isHoldingOriginalPreview;

    [ObservableProperty]
    private bool _isPreviewSuggestionVisible;

    [ObservableProperty]
    private string _previewSuggestionText = string.Empty;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartCompressionCommand))]
    [NotifyCanExecuteChangedFor(nameof(CancelCompressionCommand))]
    [NotifyCanExecuteChangedFor(nameof(ClearAllCommand))]
    private bool _isRunning;

    [ObservableProperty]
    private double _overallProgressPercent;

    [ObservableProperty]
    private bool _isDragOver;

    [ObservableProperty]
    private string _statusMessage = string.Empty;

    [ObservableProperty]
    private string _totalSummaryText = string.Empty;

    [ObservableProperty]
    private string _engineBadgeText = string.Empty;

    // Preview properties
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsPreviewVisible))]
    private bool _isPreviewOpen = true;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewViewMode))]
    [NotifyPropertyChangedFor(nameof(IsDiffMode))]
    private int _selectedPreviewViewModeIndex;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewBackdrop))]
    private int _selectedPreviewBackdropIndex;

    [ObservableProperty]
    private Bitmap? _previewBeforeBitmap;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(CopyCompressedImageCommand))]
    private Bitmap? _previewAfterBitmap;

    [ObservableProperty]
    private Bitmap? _previewDiffBitmap;

    [ObservableProperty]
    private string _previewBeforeLabel = string.Empty;

    [ObservableProperty]
    private string _previewAfterLabel = string.Empty;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(CopyCompressedImageCommand))]
    private bool _isPreviewComputing;

    [ObservableProperty]
    private string _previewComputingText = string.Empty;

    [ObservableProperty]
    private string _previewStatusText = string.Empty;

    [ObservableProperty]
    private string _previewDecisionText = string.Empty;

    [ObservableProperty]
    private string _previewQualityBadgeText = string.Empty;

    [ObservableProperty]
    private string _previewDiffText = string.Empty;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewZoomLabel))]
    private double _previewZoomFactor = 1.0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewZoomLabel))]
    private bool _previewIsFitToView = true;

    public bool HasItems => Items.Count > 0;
    public bool IsEmpty => Items.Count == 0;
    public bool IsPreviewVisible => IsPreviewOpen && HasItems;
    public bool IsSimpleMode => !IsAdvancedMode;
    public bool IsManualLossyEditable => !SmartEnabled;
    public bool IsCustomPreset => SelectedPreset.Kind == PresetKind.Custom;
    public string SelectedPresetDisplayName => SelectedPreset.DisplayName;
    public bool IsTierNearLossless => TargetSsim2 >= 87.0;
    public bool IsTierRecommended => TargetSsim2 is >= 79.0 and < 87.0;
    public bool IsTierCompact => TargetSsim2 < 79.0;
    public string TargetSsim2Label =>
        $"{TargetSsim2:0} ({(TargetSsim2 >= 88.0 ? Loc.T("ほぼ無劣化", "Near Lossless") : TargetSsim2 >= 80.0 ? Loc.T("高画質バランス", "High Quality") : Loc.T("軽量", "Compact"))})";
    public string TargetSsim2ShortLabel => Loc.T($"目標 {TargetSsim2:0}", $"Target {TargetSsim2:0}");
    public string MaxColorsLabel => Loc.T($"{MaxColors:0} 色", $"{MaxColors:0} colors");
    public string SmartModeHintText => SmartEnabled
        ? Loc.T("自動最適化 ON：視覚品質 (SSIMULACRA2) に基づき品質・色数を自動調整します", "Auto-Optimization ON: Automatically tunes quality & colors via SSIMULACRA2.")
        : Loc.T("自動最適化 OFF：下の品質・色数パラメータをそのまま適用します", "Auto-Optimization OFF: Uses manual quality & color sliders below.");
    public bool IsSameFolderMode => SelectedOutputModeIndex == (int)OutputMode.SameFolderWithSuffix;
    public bool IsOutputFolderMode => SelectedOutputModeIndex == (int)OutputMode.OutputFolder;
    public bool IsOverwriteMode => SelectedOutputModeIndex == (int)OutputMode.OverwriteOriginal;
    public CompareViewMode PreviewViewMode => (CompareViewMode)Math.Clamp(SelectedPreviewViewModeIndex, 0, 2);
    public PreviewBackdropMode PreviewBackdrop => (PreviewBackdropMode)Math.Clamp(SelectedPreviewBackdropIndex, 0, 3);
    public bool IsDiffMode => PreviewViewMode == CompareViewMode.Diff;
    public string PreviewZoomLabel => PreviewIsFitToView ? "Fit" : $"{PreviewZoomFactor * 100.0:0}%";

    public MainWindowViewModel()
        : this(null, null, null, null)
    {
    }

    public MainWindowViewModel(
        IPlatformInteractionService? platform,
        BatchCompressionService? batchService = null,
        Action<Action>? dispatchToUi = null,
        string? settingsPath = null)
    {
        _platform = platform;
        _batchService = batchService ?? new BatchCompressionService();
        _dispatchToUi = dispatchToUi ?? (action => Dispatcher.UIThread.Post(action));
        _settingsPath = settingsPath;
        _selectedParallelism = ParallelismOptions[0];

        AppStrings.Current.LanguageChanged += OnLanguageChanged;
        LoadSettings();
        _isInitializing = false;
        RefreshEngineBadge();
    }

    private static IReadOnlyList<string> BuildTextGuardLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("自動判定（UI/文字を保護）", "Auto (Protect UI & Text)"),
            loc.T("常に強く保護（文字・スクショ向け）", "Always Protect (Screenshots/Text)"),
            loc.T("オフ（写真・容量優先）", "Off (Photos / Smallest Size)"),
        ];
    }

    private static IReadOnlyList<string> BuildOutputFormatLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("元の形式のまま（自動）", "Keep Original Format (Auto)"),
            loc.T("PNG に変換 (.png)", "Convert to PNG (.png)"),
            loc.T("JPEG に変換 (.jpg)", "Convert to JPEG (.jpg)"),
            loc.T("WebP に変換 (.webp)", "Convert to WebP (.webp)"),
            loc.T("TIFF に変換 (.tif)", "Convert to TIFF (.tif)"),
            loc.T("最小形式を自動選択（WebP / JPG / PNG）", "Auto Best Format (WebP / JPG / PNG)"),
        ];
    }

    private static IReadOnlyList<string> BuildJpegSubsamplingLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("4:2:0（最小・Web標準）", "4:2:0 (Smallest / Web Standard)"),
            loc.T("4:2:2（バランス）", "4:2:2 (Balanced)"),
            loc.T("4:4:4（色劣化なし）", "4:4:4 (Best Color Precision)"),
        ];
    }

    private static IReadOnlyList<string> BuildTiffCompressionLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("Deflate（高圧縮・標準）", "Deflate (High Compression)"),
            loc.T("LZW（汎用互換）", "LZW (Wide Compatibility)"),
            loc.T("PackBits（軽量RLE）", "PackBits (Fast RLE)"),
            loc.T("無圧縮（最高速）", "Uncompressed (Fastest)"),
        ];
    }

    private static IReadOnlyList<string> BuildMetadataPolicyLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("色空間のみ保持（ICC / sRGB 推奨）", "Keep Color Profile Only (ICC / sRGB)"),
            loc.T("すべて削除（最小サイズ）", "Strip All Metadata (Smallest)"),
            loc.T("安全なメタデータをすべて保持（ICC + EXIF + DPI）", "Keep Safe Metadata (ICC + EXIF + DPI)"),
        ];
    }

    private static IReadOnlyList<string> BuildOutputModeLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("同じフォルダ（接尾辞付き）", "Same Folder (With Suffix)"),
            loc.T("指定フォルダ（階層維持可）", "Custom Folder (Keep Structure)"),
            loc.T("元のファイルを上書き（ごみ箱退避付）", "Overwrite Original (Recycle Bin Backup)"),
        ];
    }

    private static IReadOnlyList<string> BuildPreviewViewModeLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("スプリット比較", "Split View"),
            loc.T("並べて比較", "Side by Side"),
            loc.T("差分ヒートマップ", "Diff Heatmap"),
        ];
    }

    private static IReadOnlyList<string> BuildPreviewBackdropLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.T("背景: 市松模様", "Backdrop: Checkerboard"),
            loc.T("背景: 白", "Backdrop: White"),
            loc.T("背景: 黒", "Backdrop: Black"),
            loc.T("背景: 透過チェック緑", "Backdrop: Chroma Green"),
        ];
    }

    private static IReadOnlyList<ParallelismOption> BuildParallelismOptions()
    {
        AppStrings loc = AppStrings.Current;
        int auto = BatchCompressionService.DefaultDegreeOfParallelism;
        int cpu = Environment.ProcessorCount;
        var list = new List<ParallelismOption>
        {
            new(loc.T($"自動 ({auto} スレッド)", $"Auto ({auto} threads)"), 0),
            new(loc.T("1 スレッド（省負荷）", "1 thread (Low Load)"), 1),
        };

        foreach (int n in new[] { 2, 4, 8 })
        {
            if (n <= cpu && n != auto)
            {
                list.Add(new(loc.T($"{n} スレッド", $"{n} threads"), n));
            }
        }

        if (cpu > 1)
        {
            list.Add(new(loc.T($"最大 ({cpu} スレッド)", $"Max ({cpu} threads)"), cpu));
        }

        return list;
    }

    private void RebuildLocalizedLists(int parallelismDegree)
    {
        TextGuardLabels = BuildTextGuardLabels();
        OutputFormatLabels = BuildOutputFormatLabels();
        JpegSubsamplingLabels = BuildJpegSubsamplingLabels();
        TiffCompressionLabels = BuildTiffCompressionLabels();
        MetadataPolicyLabels = BuildMetadataPolicyLabels();
        OutputModeLabels = BuildOutputModeLabels();
        PreviewViewModeLabels = BuildPreviewViewModeLabels();
        PreviewBackdropLabels = BuildPreviewBackdropLabels();
        ParallelismOptions = BuildParallelismOptions();

        OnPropertyChanged(nameof(TextGuardLabels));
        OnPropertyChanged(nameof(OutputFormatLabels));
        OnPropertyChanged(nameof(JpegSubsamplingLabels));
        OnPropertyChanged(nameof(TiffCompressionLabels));
        OnPropertyChanged(nameof(MetadataPolicyLabels));
        OnPropertyChanged(nameof(OutputModeLabels));
        OnPropertyChanged(nameof(PreviewViewModeLabels));
        OnPropertyChanged(nameof(PreviewBackdropLabels));
        OnPropertyChanged(nameof(ParallelismOptions));

        SelectedParallelism = ParallelismOptions.FirstOrDefault(p => p.Degree == parallelismDegree)
            ?? ParallelismOptions[0];
    }

    private void OnLanguageChanged(object? sender, EventArgs e)
    {
        int savedTextGuard = SelectedTextGuardIndex;
        int savedOutFmt = SelectedOutputFormatIndex;
        int savedJpegSub = SelectedJpegSubsamplingIndex;
        int savedTiffComp = SelectedTiffCompressionIndex;
        int savedMeta = SelectedMetadataPolicyIndex;
        int savedOutMode = SelectedOutputModeIndex;
        int savedPreviewMode = SelectedPreviewViewModeIndex;
        int savedPreviewBackdrop = SelectedPreviewBackdropIndex;
        int savedDegree = SelectedParallelism.Degree;

        _refreshingLocalization = true;
        try
        {
            RebuildLocalizedLists(savedDegree);

            SelectedTextGuardIndex = savedTextGuard;
            SelectedOutputFormatIndex = savedOutFmt;
            SelectedJpegSubsamplingIndex = savedJpegSub;
            SelectedTiffCompressionIndex = savedTiffComp;
            SelectedMetadataPolicyIndex = savedMeta;
            SelectedOutputModeIndex = savedOutMode;
            SelectedPreviewViewModeIndex = savedPreviewMode;
            SelectedPreviewBackdropIndex = savedPreviewBackdrop;

            OnPropertyChanged(nameof(SelectedTextGuardIndex));
            OnPropertyChanged(nameof(SelectedOutputFormatIndex));
            OnPropertyChanged(nameof(SelectedJpegSubsamplingIndex));
            OnPropertyChanged(nameof(SelectedTiffCompressionIndex));
            OnPropertyChanged(nameof(SelectedMetadataPolicyIndex));
            OnPropertyChanged(nameof(SelectedOutputModeIndex));
            OnPropertyChanged(nameof(SelectedPreviewViewModeIndex));
            OnPropertyChanged(nameof(SelectedPreviewBackdropIndex));
        }
        finally
        {
            _refreshingLocalization = false;
        }

        foreach (PresetCardViewModel card in PresetCards)
        {
            card.RefreshLocalization();
        }

        PresetDescription = SelectedPreset.Description;
        OnPropertyChanged(nameof(SelectedPreset));
        OnPropertyChanged(nameof(SelectedPresetDisplayName));
        OnPropertyChanged(nameof(TargetSsim2Label));
        OnPropertyChanged(nameof(TargetSsim2ShortLabel));
        OnPropertyChanged(nameof(MaxColorsLabel));
        OnPropertyChanged(nameof(SmartModeHintText));

        UpdateFilterCounts();
        UpdateSummary();
        if (IsBatchSummaryVisible && _lastBatchStats.HasValue)
        {
            RefreshBatchSummaryLocalization();
        }

        foreach (QueueItemViewModel item in Items)
        {
            item.RefreshLocalization();
        }

        if (!IsRunning && _lastBatchStats is { } st)
        {
            StatusMessage = Loc.T(
                $"完了: {st.CompletedCount} / {st.TotalCount} 件を処理しました。",
                $"Done: processed {st.CompletedCount} / {st.TotalCount} item(s).");
        }
        else if (!IsRunning && Items.Count == 0)
        {
            StatusMessage = Loc.T(
                "準備完了（PNG / JPEG / WebP / TIFF / BMP / GIF をドロップ、または Ctrl+V）",
                "Ready (Drop PNG / JPEG / WebP / TIFF / BMP / GIF, or press Ctrl+V)");
        }

        if (SelectedItem is null)
        {
            PreviewBeforeLabel = Loc.T("元画像", "Original");
            PreviewAfterLabel = Loc.T("圧縮後", "Compressed");
            PreviewComputingText = Loc.T("プレビュー計算中...", "Computing preview...");
            PreviewStatusText = Loc.T(
                "画像を選択するとリアルタイムに圧縮プレビューを計算します",
                "Select an image for live compression preview");
        }
        else if (IsPreviewOpen && !_isInitializing)
        {
            ScheduleLivePreview(debounceMs: 30);
        }
    }

    private void LoadSettings()
    {
        AppSettings s = AppSettingsService.Load(_settingsPath);
        _applyingPreset = true;
        _refreshingLocalization = true;
        try
        {
            SelectedLanguageIndex = (int)s.Language;
            AppStrings.Current.SetLanguage(s.Language);
            RebuildLocalizedLists(s.ParallelismDegree);

            SelectedPreset = Presets.FirstOrDefault(p => p.Kind == s.Preset) ?? CompressionPresetDefinition.SmartAuto;
            PresetDescription = SelectedPreset.Description;
            SyncPresetCards(SelectedPreset.Kind);
            IsAdvancedMode = s.IsAdvancedMode;
            SmartEnabled = s.SmartEnabled;
            TargetSsim2 = Math.Clamp(s.TargetSsim2, 50.0, 98.0);
            SelectedTextGuardIndex = Math.Clamp(s.TextGuardIndex, 0, 2);
            SelectedOutputFormatIndex = Math.Clamp(s.OutputFormatIndex, 0, 5);
            LossyEnabled = s.LossyEnabled;
            MaxColors = Math.Clamp(s.MaxColors, 2, 256);
            DitheringPercent = Math.Clamp(s.DitheringPercent, 0, 100);
            OptimizationLevel = Math.Clamp(s.OptimizationLevel, 0, 6);
            ZopfliEnabled = s.ZopfliEnabled;
            JpegQuality = Math.Clamp(s.JpegQuality, 1, 100);
            JpegProgressive = s.JpegProgressive;
            SelectedJpegSubsamplingIndex = Math.Clamp(s.JpegSubsamplingIndex, 0, 2);
            WebPLossless = s.WebPLossless;
            WebPQuality = Math.Clamp(s.WebPQuality, 0, 100);
            WebPMethod = Math.Clamp(s.WebPMethod, 0, 6);
            SelectedTiffCompressionIndex = Math.Clamp(s.TiffCompressionIndex, 0, 3);
            SelectedMetadataPolicyIndex = Math.Clamp(s.MetadataPolicyIndex, 0, 2);
            KeepOriginalIfLarger = s.KeepOriginalIfLarger;
            PreserveTimestamps = s.PreserveTimestamps;
            SelectedOutputModeIndex = Math.Clamp(s.OutputModeIndex, 0, 2);
            OutputSuffix = string.IsNullOrWhiteSpace(s.OutputSuffix) ? "_min" : s.OutputSuffix;
            OutputDirectory = s.OutputDirectory ?? string.Empty;
            PreserveFolderStructure = s.PreserveFolderStructure;
            BackupToRecycleBin = s.BackupToRecycleBin;
            IsPreviewOpen = s.IsPreviewOpen;
            SelectedPreviewViewModeIndex = Math.Clamp(s.PreviewViewModeIndex, 0, 2);
            SelectedPreviewBackdropIndex = Math.Clamp(s.PreviewBackdropIndex, 0, 3);

            StatusMessage = Loc.T(
                "準備完了（PNG / JPEG / WebP / TIFF / BMP / GIF をドロップ、または Ctrl+V）",
                "Ready (Drop PNG / JPEG / WebP / TIFF / BMP / GIF, or press Ctrl+V)");
            TotalSummaryText = Loc.T("ファイルなし", "No files");
            PreviewBeforeLabel = Loc.T("元画像", "Original");
            PreviewAfterLabel = Loc.T("圧縮後", "Compressed");
            PreviewComputingText = Loc.T("プレビュー計算中...", "Computing preview...");
            PreviewStatusText = Loc.T(
                "画像を選択するとリアルタイムに圧縮プレビューを計算します",
                "Select an image for live compression preview");
            UpdateFilterCounts();
        }
        finally
        {
            _refreshingLocalization = false;
            _applyingPreset = false;
        }
    }

    public void SaveSettings()
    {
        var settings = new AppSettings
        {
            Preset = SelectedPreset.Kind,
            Language = (AppLanguage)Math.Clamp(SelectedLanguageIndex, 0, 2),
            SmartEnabled = SmartEnabled,
            TargetSsim2 = Math.Clamp(TargetSsim2, 50.0, 98.0),
            TextGuardIndex = SelectedTextGuardIndex,
            IsAdvancedMode = IsAdvancedMode,
            OutputFormatIndex = SelectedOutputFormatIndex,
            LossyEnabled = LossyEnabled,
            MaxColors = Math.Clamp((int)Math.Round(MaxColors), 2, 256),
            DitheringPercent = Math.Clamp((int)Math.Round(DitheringPercent), 0, 100),
            OptimizationLevel = Math.Clamp((int)Math.Round(OptimizationLevel), 0, 6),
            ZopfliEnabled = ZopfliEnabled,
            JpegQuality = Math.Clamp((int)Math.Round(JpegQuality), 1, 100),
            JpegProgressive = JpegProgressive,
            JpegSubsamplingIndex = SelectedJpegSubsamplingIndex,
            WebPLossless = WebPLossless,
            WebPQuality = Math.Clamp((int)Math.Round(WebPQuality), 0, 100),
            WebPMethod = Math.Clamp((int)Math.Round(WebPMethod), 0, 6),
            TiffCompressionIndex = SelectedTiffCompressionIndex,
            MetadataPolicyIndex = SelectedMetadataPolicyIndex,
            KeepOriginalIfLarger = KeepOriginalIfLarger,
            PreserveTimestamps = PreserveTimestamps,
            OutputModeIndex = SelectedOutputModeIndex,
            OutputSuffix = string.IsNullOrWhiteSpace(OutputSuffix) ? "_min" : OutputSuffix.Trim(),
            OutputDirectory = OutputDirectory,
            PreserveFolderStructure = PreserveFolderStructure,
            BackupToRecycleBin = BackupToRecycleBin,
            ParallelismDegree = SelectedParallelism.Degree,
            IsPreviewOpen = IsPreviewOpen,
            PreviewViewModeIndex = SelectedPreviewViewModeIndex,
            PreviewBackdropIndex = SelectedPreviewBackdropIndex,
        };

        try
        {
            AppSettingsService.Save(settings, _settingsPath);
        }
        catch
        {
            // Non-fatal on shutdown.
        }
    }

    private void RefreshEngineBadge()
    {
        try
        {
            uint abi = OripixNativeEngine.GetAbiVersion();
            EngineBadgeText = $"Rust Engine ABI v{abi}";
        }
        catch (Exception ex)
        {
            EngineBadgeText = $"Engine Error: {ex.Message}";
        }
    }

    partial void OnSelectedLanguageIndexChanged(int value)
    {
        if (_isInitializing || _refreshingLocalization || value < 0)
        {
            return;
        }

        AppStrings.Current.SetLanguage((AppLanguage)Math.Clamp(value, 0, 2));
    }

    partial void OnSelectedItemChanged(QueueItemViewModel? value)
    {
        if (_isInitializing || _refreshingLocalization)
        {
            return;
        }

        if (value is not null && SelectedOutputFormatIndex == 0)
        {
            SyncTabToFormat(FileDiscoveryService.GuessFormatFromExtension(value.FullPath));
        }

        ScheduleLivePreview(debounceMs: 40);
    }

    partial void OnSelectedOutputFormatIndexChanged(int value)
    {
        if (_isInitializing || _refreshingLocalization || value < 0)
        {
            return;
        }

        if (value is >= 1 and <= 4)
        {
            SelectedSettingsTabIndex = value - 1;
        }
        else if (SelectedItem is not null)
        {
            SyncTabToFormat(FileDiscoveryService.GuessFormatFromExtension(SelectedItem.FullPath));
        }

        ScheduleLivePreview(debounceMs: 80);
    }

    private void SyncTabToFormat(NativeImageFormat fmt)
    {
        SelectedSettingsTabIndex = fmt switch
        {
            NativeImageFormat.Jpeg => 1,
            NativeImageFormat.WebP => 2,
            NativeImageFormat.Tiff => 3,
            _ => 0,
        };
    }

    partial void OnIsPreviewOpenChanged(bool value)
    {
        if (!_isInitializing && !_refreshingLocalization && value)
        {
            ScheduleLivePreview(debounceMs: 20);
        }
    }

    partial void OnSelectedPreviewViewModeIndexChanged(int value)
    {
        if (!_isInitializing
            && !_refreshingLocalization
            && !IsPreviewComputing
            && value == (int)CompareViewMode.Diff
            && PreviewDiffBitmap is null
            && PreviewBeforeBitmap is not null
            && PreviewAfterBitmap is not null)
        {
            ComputeDiffOnlyAsync();
        }
    }

    partial void OnSelectedPresetChanged(CompressionPresetDefinition value)
    {
        if (value is null || _applyingPreset || _refreshingLocalization)
        {
            return;
        }

        PresetDescription = value.Description;
        SyncPresetCards(value.Kind);
        if (value.Kind == PresetKind.Custom)
        {
            return;
        }

        _applyingPreset = true;
        try
        {
            SmartEnabled = value.SmartEnabled;
            TargetSsim2 = value.TargetSsim2;
            SelectedTextGuardIndex = (int)value.TextGuard;
            SelectedOutputFormatIndex = Math.Clamp(value.OutputFormatIndex, 0, 5);
            LossyEnabled = value.LossyEnabled;
            MaxColors = value.MaxColors;
            DitheringPercent = value.DitheringLevel * 100.0;
            OptimizationLevel = value.OptimizationLevel;
            ZopfliEnabled = value.ZopfliEnabled;
            JpegQuality = value.JpegQuality;
            JpegProgressive = value.JpegProgressive;
            SelectedJpegSubsamplingIndex = value.JpegChromaSubsampling;
            WebPLossless = value.WebPLossless;
            WebPQuality = value.WebPQuality;
            WebPMethod = value.WebPMethod;
            SelectedTiffCompressionIndex = value.TiffCompression;
            SelectedMetadataPolicyIndex = value.MetadataPolicy switch
            {
                NativeMetadataPolicy.StripAll => 1,
                NativeMetadataPolicy.KeepAllSafe => 2,
                _ => 0,
            };
        }
        finally
        {
            _applyingPreset = false;
        }

        if (!_isInitializing)
        {
            ScheduleLivePreview(debounceMs: 100);
        }
    }

    private void SyncPresetCards(PresetKind activeKind)
    {
        foreach (PresetCardViewModel card in PresetCards)
        {
            card.IsSelected = card.Definition.Kind == activeKind;
        }
    }

    partial void OnSmartEnabledChanged(bool value) => OnCompressionSettingEdited();
    partial void OnTargetSsim2Changed(double value) => OnCompressionSettingEdited();
    partial void OnSelectedTextGuardIndexChanged(int value) => OnCompressionSettingEdited();
    partial void OnLossyEnabledChanged(bool value) => OnCompressionSettingEdited();
    partial void OnMaxColorsChanged(double value) => OnCompressionSettingEdited();
    partial void OnDitheringPercentChanged(double value) => OnCompressionSettingEdited();
    partial void OnOptimizationLevelChanged(double value) => OnCompressionSettingEdited();
    partial void OnZopfliEnabledChanged(bool value) => OnCompressionSettingEdited();
    partial void OnJpegQualityChanged(double value) => OnCompressionSettingEdited();
    partial void OnJpegProgressiveChanged(bool value) => OnCompressionSettingEdited();
    partial void OnSelectedJpegSubsamplingIndexChanged(int value) => OnCompressionSettingEdited();
    partial void OnWebPLosslessChanged(bool value) => OnCompressionSettingEdited();
    partial void OnWebPQualityChanged(double value) => OnCompressionSettingEdited();
    partial void OnWebPMethodChanged(double value) => OnCompressionSettingEdited();
    partial void OnSelectedTiffCompressionIndexChanged(int value) => OnCompressionSettingEdited();
    partial void OnSelectedMetadataPolicyIndexChanged(int value) => OnCompressionSettingEdited();

    partial void OnKeepOriginalIfLargerChanged(bool value)
    {
        if (!_isInitializing)
        {
            ScheduleLivePreview(debounceMs: 150);
        }
    }

    partial void OnSelectedFilterIndexChanged(int value)
    {
        if (_updatingFilters || _refreshingLocalization)
        {
            return;
        }

        RebuildFilteredItems();
    }

    private void OnCompressionSettingEdited()
    {
        if (_applyingPreset || _isInitializing || _refreshingLocalization)
        {
            return;
        }

        if (SelectedPreset.Kind != PresetKind.Custom)
        {
            SelectedPreset = CompressionPresetDefinition.Custom;
        }

        ScheduleLivePreview(debounceMs: 200);
    }

    private void ScheduleLivePreview(int debounceMs)
    {
        if (_disposed || !IsPreviewOpen)
        {
            return;
        }

        CancelAndDispose(ref _previewCts);

        QueueItemViewModel? target = SelectedItem;
        if (target is null)
        {
            ClearPreviewBitmaps();
            PreviewStatusText = Loc.T("画像を選択するとリアルタイムに圧縮プレビューを計算します", "Select an image for live compression preview");
            PreviewDecisionText = string.Empty;
            PreviewQualityBadgeText = string.Empty;
            PreviewDiffText = string.Empty;
            IsPreviewComputing = false;
            return;
        }

        var cts = new CancellationTokenSource();
        _previewCts = cts;
        long seq = Interlocked.Increment(ref _previewSequence);
        string sourcePath = target.FullPath;
        CompressionOptions options = BuildCompressionOptions(forPreview: true);
        bool wantDiff = PreviewViewMode == CompareViewMode.Diff;

        IsPreviewComputing = true;
        PreviewComputingText = SmartEnabled
            ? Loc.T("最適画質を探索中...", "Searching optimal quality...")
            : Loc.T("プレビュー計算中...", "Computing preview...");
        PreviewStatusText = SmartEnabled
            ? Loc.T($"最適画質を探索中: {target.FileName}...", $"Searching optimal quality: {target.FileName}...")
            : Loc.T($"プレビュー計算中: {target.FileName}...", $"Computing preview: {target.FileName}...");

        _ = Task.Run(async () =>
        {
            try
            {
                if (debounceMs > 0)
                {
                    await Task.Delay(debounceMs, cts.Token);
                }

                if (cts.Token.IsCancellationRequested || !File.Exists(sourcePath))
                {
                    return;
                }

                byte[] sourceBytes;
                if (string.Equals(_cachedSourcePath, sourcePath, StringComparison.OrdinalIgnoreCase) && _cachedSourceBytes is not null)
                {
                    sourceBytes = _cachedSourceBytes;
                }
                else
                {
                    sourceBytes = await File.ReadAllBytesAsync(sourcePath, cts.Token);
                    _cachedSourcePath = sourcePath;
                    _cachedSourceBytes = sourceBytes;
                }

                cts.Token.ThrowIfCancellationRequested();

                Bitmap? decodedBefore = null;
                if (PreviewBeforeBitmap is null || !string.Equals(PreviewBeforeLabelPath, sourcePath, StringComparison.OrdinalIgnoreCase))
                {
                    decodedBefore = DecodePreviewBitmap(sourceBytes);
                }

                var sw = Stopwatch.StartNew();
                CompressionOutput compressed = OripixNativeEngine.Compress(
                    sourceBytes,
                    options,
                    progress: null,
                    cancellationToken: cts.Token);
                sw.Stop();

                if (cts.Token.IsCancellationRequested)
                {
                    decodedBefore?.Dispose();
                    return;
                }

                byte[] afterBytes = compressed.Data ?? sourceBytes;
                Bitmap? decodedAfter = null;
                DiffResult? diffResult = null;

                if (compressed.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal)
                {
                    decodedAfter = DecodePreviewBitmap(afterBytes);

                    Bitmap? beforeForDiff = decodedBefore ?? PreviewBeforeBitmap ?? decodedAfter;
                    if ((wantDiff || PreviewViewMode == CompareViewMode.Diff) && beforeForDiff is not null && decodedAfter is not null)
                    {
                        diffResult = DiffImageService.GenerateDiff(beforeForDiff, decodedAfter);
                    }
                }

                string? suggestionText = null;
                if (!cts.Token.IsCancellationRequested
                    && options.OutputFormat == NativeImageFormat.Auto
                    && !options.FormatAutoSelect
                    && compressed.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal
                    && compressed.DetectedFormat == NativeImageFormat.Png
                    && afterBytes.Length >= 80 * 1024
                    && (compressed.OutputColorType is NativeColorType.Rgb or NativeColorType.Rgba || afterBytes.Length >= 250 * 1024))
                {
                    CompressionOutput probeWebp = OripixNativeEngine.Compress(
                        sourceBytes,
                        new CompressionOptions
                        {
                            OutputFormat = NativeImageFormat.WebP,
                            MetadataPolicy = options.MetadataPolicy,
                            FallbackIfLarger = false,
                            SmartMode = NativeSmartMode.Off,
                            WebPLossless = false,
                            WebPQuality = 82.0f,
                            WebPMethod = 2,
                        },
                        progress: null,
                        cancellationToken: cts.Token);

                    if (!cts.Token.IsCancellationRequested
                        && probeWebp.Status == NativeStatusCode.Ok
                        && probeWebp.Data is not null
                        && probeWebp.Data.Length > 0
                        && probeWebp.Data.Length * 4L <= afterBytes.Length * 3L)
                    {
                        long saved = afterBytes.Length - probeWebp.Data.Length;
                        string pct = FormattingHelper.FormatSavingsPercent(afterBytes.Length, probeWebp.Data.Length);
                        suggestionText = Loc.T(
                            $"WebP に変換するとさらに {FormattingHelper.FormatBytes(saved)} ({pct}) 軽くなります",
                            $"Converting to WebP saves another {FormattingHelper.FormatBytes(saved)} ({pct})");
                    }
                }

                _dispatchToUi(() =>
                {
                    if (_disposed || cts.Token.IsCancellationRequested || seq != Volatile.Read(ref _previewSequence))
                    {
                        decodedBefore?.Dispose();
                        decodedAfter?.Dispose();
                        diffResult?.Bitmap.Dispose();
                        return;
                    }

                    if (decodedBefore is not null)
                    {
                        Bitmap? oldBefore = PreviewBeforeBitmap;
                        PreviewBeforeLabelPath = sourcePath;
                        PreviewBeforeBitmap = decodedBefore;
                        oldBefore?.Dispose();
                    }

                    Bitmap? oldAfter = PreviewAfterBitmap;
                    PreviewAfterBitmap = decodedAfter;
                    oldAfter?.Dispose();

                    Bitmap? oldDiff = PreviewDiffBitmap;
                    PreviewDiffBitmap = diffResult?.Bitmap;
                    oldDiff?.Dispose();

                    if (compressed.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal)
                    {
                        _lastPreviewBytes = afterBytes;
                        _lastPreviewFormat = compressed.DetectedFormat;
                        _lastPreviewSourcePath = sourcePath;
                    }
                    else
                    {
                        _lastPreviewBytes = null;
                        _lastPreviewFormat = NativeImageFormat.Auto;
                        _lastPreviewSourcePath = null;
                    }

                    PreviewBeforeLabel = Loc.T($"元画像 ({FormattingHelper.FormatBytes(sourceBytes.Length)})", $"Original ({FormattingHelper.FormatBytes(sourceBytes.Length)})");

                    if (compressed.Status == NativeStatusCode.FallbackOriginal)
                    {
                        PreviewAfterLabel = Loc.T($"元を維持 ({FormattingHelper.FormatBytes(sourceBytes.Length)})", $"Kept Orig ({FormattingHelper.FormatBytes(sourceBytes.Length)})");
                        PreviewQualityBadgeText = Loc.T("完全可逆 (100)", "Lossless (100)");
                        PreviewDecisionText = compressed.DecisionFlags.HasFlag(NativeDecisionFlags.SmartUsed)
                            ? Loc.T("元画像がすでに最適サイズです", "Source is already at optimal size")
                            : string.Empty;
                        PreviewStatusText = Loc.T(
                            $"元: {FormattingHelper.FormatBytes(sourceBytes.Length)} → 元画像を維持 (0.0%) | {sw.ElapsedMilliseconds} ms",
                            $"Orig: {FormattingHelper.FormatBytes(sourceBytes.Length)} → Kept original (0.0%) | {sw.ElapsedMilliseconds} ms");
                    }
                    else if (compressed.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless)
                    {
                        string pct = FormattingHelper.FormatSavingsPercent(sourceBytes.Length, afterBytes.Length);
                        string fmtName = compressed.DetectedFormat == NativeImageFormat.Auto
                            ? string.Empty
                            : compressed.DetectedFormat.ToString().ToUpperInvariant();
                        string colorInfo = compressed.OutputColorType == NativeColorType.Indexed && compressed.PaletteColors > 0
                            ? Loc.T($"{fmtName} / Indexed ({compressed.PaletteColors}色)", $"{fmtName} / Indexed ({compressed.PaletteColors}c)")
                            : $"{fmtName} / {compressed.OutputColorType}";
                        string tag = compressed.Status == NativeStatusCode.FallbackLossless ? Loc.T("APNG可逆", "APNG Lossless") : fmtName;
                        string decision = FormattingHelper.FormatDecisionSummary(
                            compressed.DetectedFormat,
                            compressed.SelectedQuality,
                            compressed.SelectedColors,
                            compressed.PaletteColors,
                            compressed.DecisionFlags);
                        string labelPrefix = !string.IsNullOrEmpty(decision)
                            ? decision
                                .Replace("自動: ", string.Empty)
                                .Replace("推定: ", string.Empty)
                                .Replace("最適形式: ", string.Empty)
                                .Replace("Auto: ", string.Empty)
                                .Replace("Est.: ", string.Empty)
                                .Replace("Best Format: ", string.Empty)
                            : tag;

                        PreviewAfterLabel = $"{labelPrefix} ({FormattingHelper.FormatBytes(afterBytes.Length)} / {pct})";
                        PreviewQualityBadgeText = compressed.AchievedSsim2 is float ssim2
                            ? FormattingHelper.FormatPerceptualQualityLabel(ssim2)
                            : string.Empty;
                        PreviewDecisionText = decision;
                        PreviewStatusText = Loc.T(
                            $"元: {FormattingHelper.FormatBytes(sourceBytes.Length)} → 予測: {FormattingHelper.FormatBytes(afterBytes.Length)} ({pct}) | {colorInfo} | {sw.ElapsedMilliseconds} ms",
                            $"Orig: {FormattingHelper.FormatBytes(sourceBytes.Length)} → Est: {FormattingHelper.FormatBytes(afterBytes.Length)} ({pct}) | {colorInfo} | {sw.ElapsedMilliseconds} ms");
                    }
                    else
                    {
                        PreviewAfterLabel = Loc.T("エラー", "Error");
                        PreviewQualityBadgeText = string.Empty;
                        PreviewDecisionText = string.Empty;
                        PreviewStatusText = Loc.T($"プレビュー失敗: {compressed.ErrorMessage}", $"Preview failed: {compressed.ErrorMessage}");
                    }

                    PreviewDiffText = diffResult is not null
                        ? Loc.T(
                            $"差分ピクセル: {diffResult.Metrics.ChangedPixelPercent:0.0}% | 最大Δ: {diffResult.Metrics.MaxChannelDelta}",
                            $"Changed: {diffResult.Metrics.ChangedPixelPercent:0.0}% | Max Δ: {diffResult.Metrics.MaxChannelDelta}")
                        : string.Empty;

                    PreviewSuggestionText = suggestionText ?? string.Empty;
                    IsPreviewSuggestionVisible = !string.IsNullOrEmpty(suggestionText);

                    IsPreviewComputing = false;
                    CopyCompressedImageCommand.NotifyCanExecuteChanged();

                    if (PreviewViewMode == CompareViewMode.Diff
                        && PreviewDiffBitmap is null
                        && PreviewBeforeBitmap is not null
                        && PreviewAfterBitmap is not null)
                    {
                        ComputeDiffOnlyAsync();
                    }
                });
            }
            catch (OperationCanceledException)
            {
                // Superseded by newer slider/selection event.
            }
            catch (Exception ex)
            {
                _dispatchToUi(() =>
                {
                    if (!_disposed && seq == Volatile.Read(ref _previewSequence))
                    {
                        PreviewStatusText = Loc.T($"プレビューエラー: {ex.Message}", $"Preview error: {ex.Message}");
                        IsPreviewComputing = false;
                    }
                });
            }
        });
    }

    private static Bitmap? DecodePreviewBitmap(byte[] bytes)
    {
        try
        {
            using var ms = new MemoryStream(bytes, writable: false);
            return new Bitmap(ms);
        }
        catch
        {
            // Fallback for formats not natively decoded by Skia on Windows (e.g., TIFF)
            DecodedRgbaImage decoded = OripixNativeEngine.DecodeRgba(bytes);
            if (decoded.Status != NativeStatusCode.Ok || decoded.RgbaPixels is null || decoded.Width == 0 || decoded.Height == 0)
            {
                return null;
            }

            var wb = new WriteableBitmap(
                new PixelSize((int)decoded.Width, (int)decoded.Height),
                new Vector(96, 96),
                PixelFormat.Rgba8888,
                AlphaFormat.Unpremul);

            using (var fb = wb.Lock())
            {
                int rowBytes = (int)decoded.Width * 4;
                if (fb.RowBytes == rowBytes)
                {
                    Marshal.Copy(decoded.RgbaPixels, 0, fb.Address, decoded.RgbaPixels.Length);
                }
                else
                {
                    for (int y = 0; y < (int)decoded.Height; y++)
                    {
                        Marshal.Copy(decoded.RgbaPixels, y * rowBytes, fb.Address + y * fb.RowBytes, rowBytes);
                    }
                }
            }

            return wb;
        }
    }

    private string? PreviewBeforeLabelPath { get; set; }

    private void ComputeDiffOnlyAsync()
    {
        Bitmap? before = PreviewBeforeBitmap;
        Bitmap? after = PreviewAfterBitmap;
        if (before is null || after is null)
        {
            return;
        }

        long seq = Volatile.Read(ref _previewSequence);
        _ = Task.Run(() =>
        {
            try
            {
                DiffResult diff = DiffImageService.GenerateDiff(before, after);
                _dispatchToUi(() =>
                {
                    if (_disposed || seq != Volatile.Read(ref _previewSequence))
                    {
                        diff.Bitmap.Dispose();
                        return;
                    }

                    Bitmap? oldDiff = PreviewDiffBitmap;
                    PreviewDiffBitmap = diff.Bitmap;
                    oldDiff?.Dispose();
                    PreviewDiffText = Loc.T(
                        $"差分ピクセル: {diff.Metrics.ChangedPixelPercent:0.0}% | 最大Δ: {diff.Metrics.MaxChannelDelta}",
                        $"Changed: {diff.Metrics.ChangedPixelPercent:0.0}% | Max Δ: {diff.Metrics.MaxChannelDelta}");
                });
            }
            catch
            {
                // Ignore transient diff errors.
            }
        });
    }

    private void ClearPreviewBitmaps()
    {
        Bitmap? oldBefore = PreviewBeforeBitmap;
        Bitmap? oldAfter = PreviewAfterBitmap;
        Bitmap? oldDiff = PreviewDiffBitmap;

        PreviewBeforeBitmap = null;
        PreviewAfterBitmap = null;
        PreviewDiffBitmap = null;
        PreviewBeforeLabelPath = null;
        _cachedSourcePath = null;
        _cachedSourceBytes = null;
        _lastPreviewBytes = null;
        _lastPreviewFormat = NativeImageFormat.Auto;
        _lastPreviewSourcePath = null;
        IsPreviewSuggestionVisible = false;
        PreviewSuggestionText = string.Empty;

        oldBefore?.Dispose();
        oldAfter?.Dispose();
        oldDiff?.Dispose();
        CopyCompressedImageCommand.NotifyCanExecuteChanged();
    }

    [RelayCommand]
    private void SelectPreset(PresetCardViewModel? card)
    {
        if (card is not null)
        {
            SelectedPreset = card.Definition;
        }
    }

    [RelayCommand]
    private void SetSimpleMode() => IsAdvancedMode = false;

    [RelayCommand]
    private void SetAdvancedMode() => IsAdvancedMode = true;

    [RelayCommand]
    private void SelectSmartTier(string? tier)
    {
        double target = tier switch
        {
            "0" => 89.0,
            "2" => 75.0,
            _ => 83.0,
        };
        SmartEnabled = true;
        TargetSsim2 = target;
    }

    [RelayCommand]
    private void TogglePreview() => IsPreviewOpen = !IsPreviewOpen;

    [RelayCommand]
    private void RefreshPreview() => ScheduleLivePreview(debounceMs: 0);

    private bool CanCopyCompressedImage() => PreviewAfterBitmap is not null && !IsPreviewComputing;

    [RelayCommand(CanExecute = nameof(CanCopyCompressedImage))]
    private async Task CopyCompressedImageAsync()
    {
        if (_platform is null || PreviewAfterBitmap is null)
        {
            return;
        }

        string? filePath = null;
        if (_lastPreviewBytes is not null)
        {
            try
            {
                string stem = Path.GetFileNameWithoutExtension(_lastPreviewSourcePath ?? "oripix");
                string ext = _lastPreviewFormat switch
                {
                    NativeImageFormat.Png => ".png",
                    NativeImageFormat.Jpeg => ".jpg",
                    NativeImageFormat.WebP => ".webp",
                    NativeImageFormat.Tiff => ".tif",
                    _ => Path.GetExtension(_lastPreviewSourcePath ?? ".png"),
                };
                if (string.IsNullOrWhiteSpace(ext))
                {
                    ext = ".png";
                }
                string dir = Path.Combine(Path.GetTempPath(), "Oripix", "ClipboardOut");
                Directory.CreateDirectory(dir);
                filePath = Path.Combine(dir, $"{stem}_min{ext}");
                await File.WriteAllBytesAsync(filePath, _lastPreviewBytes);
            }
            catch
            {
                filePath = null;
            }
        }

        bool copied = await _platform.CopyImageToClipboardAsync(PreviewAfterBitmap, filePath);
        if (copied)
        {
            string sizePart = _lastPreviewBytes is not null
                ? $" ({FormattingHelper.FormatBytes(_lastPreviewBytes.Length)})"
                : string.Empty;
            StatusMessage = Loc.T(
                $"圧縮後の画像をクリップボードにコピーしました{sizePart}。",
                $"Copied compressed image to clipboard{sizePart}.");
        }
        else
        {
            StatusMessage = Loc.T("クリップボードへのコピーに失敗しました。", "Failed to copy image to clipboard.");
        }
    }

    [RelayCommand]
    private void OpenBatchOutputFolder()
    {
        if (_platform is null || string.IsNullOrWhiteSpace(_lastBatchOpenTarget))
        {
            return;
        }

        _platform.OpenFolderInExplorer(_lastBatchOpenTarget);
    }

    [RelayCommand]
    private void DismissBatchSummary() => IsBatchSummaryVisible = false;

    [RelayCommand]
    private void ApplySuggestedWebP()
    {
        SelectedOutputFormatIndex = 3;
        IsPreviewSuggestionVisible = false;
    }

    [RelayCommand]
    private void DismissPreviewSuggestion() => IsPreviewSuggestionVisible = false;

    [RelayCommand]
    private void ZoomFit() => PreviewIsFitToView = true;

    [RelayCommand]
    private void Zoom100()
    {
        PreviewIsFitToView = false;
        PreviewZoomFactor = 1.0;
    }

    [RelayCommand]
    private void Zoom200()
    {
        PreviewIsFitToView = false;
        PreviewZoomFactor = 2.0;
    }

    [RelayCommand]
    private void Zoom400()
    {
        PreviewIsFitToView = false;
        PreviewZoomFactor = 4.0;
    }

    public int AddPaths(IEnumerable<string> paths, bool isClipboardStaging = false)
    {
        var discovered = FileDiscoveryService.Discover(paths, _itemLookup.Keys, isClipboardStaging);
        if (discovered.Count == 0)
        {
            StatusMessage = Loc.T("追加可能な新規画像ファイルが見つかりませんでした。", "No new supported image files found.");
            return 0;
        }

        var addedItems = new List<QueueItemViewModel>(discovered.Count);
        QueueItemViewModel? firstAdded = null;
        foreach (DiscoveredImage img in discovered)
        {
            var vm = new QueueItemViewModel(img);
            Items.Add(vm);
            _itemLookup[img.FullPath] = vm;
            addedItems.Add(vm);
            firstAdded ??= vm;
        }

        NotifyQueueCountsChanged();
        RebuildFilteredItems();
        UpdateSummary();

        if (SelectedItem is null && firstAdded is not null)
        {
            SelectedItem = firstAdded;
        }

        EnqueueMetadataAndThumbnails(addedItems);

        StatusMessage = Loc.T($"{discovered.Count} 件の画像を追加しました。", $"Added {discovered.Count} image(s) to queue.");
        return discovered.Count;
    }

    private void EnqueueMetadataAndThumbnails(IReadOnlyList<QueueItemViewModel> addedItems)
    {
        CancellationToken ct = _thumbCts.Token;
        foreach (QueueItemViewModel vm in addedItems)
        {
            string path = vm.FullPath;
            _ = Task.Run(async () =>
            {
                bool acquired = false;
                try
                {
                    await _thumbGate.WaitAsync(ct);
                    acquired = true;
                    if (ct.IsCancellationRequested || _disposed)
                    {
                        return;
                    }

                    bool hasHeader = ImageHeaderReader.TryRead(path, out ImageHeaderInfo header);
                    Bitmap? thumb = TryDecodeThumbnail(path);

                    _dispatchToUi(() =>
                    {
                        if (_disposed || ct.IsCancellationRequested || !_itemLookup.TryGetValue(path, out var current) || !ReferenceEquals(current, vm))
                        {
                            thumb?.Dispose();
                            return;
                        }

                        if (hasHeader)
                        {
                            vm.ApplyHeaderInfo(header.Width, header.Height, header.Format);
                        }

                        if (thumb is not null)
                        {
                            vm.SetThumbnail(thumb);
                        }
                    });
                }
                catch (OperationCanceledException)
                {
                    // Cancelled via queue clear/dispose.
                }
                catch
                {
                    // Non-fatal metadata/thumbnail probe failure.
                }
                finally
                {
                    if (acquired)
                    {
                        _thumbGate.Release();
                    }
                }
            }, ct);
        }
    }

    private static Bitmap? TryDecodeThumbnail(string path)
    {
        try
        {
            using var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
            return Bitmap.DecodeToWidth(fs, 72);
        }
        catch
        {
            return null;
        }
    }

    [RelayCommand]
    private async Task AddFilesAsync()
    {
        if (_platform is null) return;
        var files = await _platform.PickImageFilesAsync();
        if (files.Count > 0)
        {
            AddPaths(files);
        }
    }

    [RelayCommand]
    private async Task AddFoldersAsync()
    {
        if (_platform is null) return;
        var folders = await _platform.PickFoldersAsync();
        if (folders.Count > 0)
        {
            AddPaths(folders);
        }
    }

    [RelayCommand]
    private async Task PasteFromClipboardAsync()
    {
        if (_platform is null) return;
        var paths = await _platform.PasteFromClipboardAsync();
        if (paths.Count > 0)
        {
            AddPaths(paths, isClipboardStaging: true);
        }
        else
        {
            StatusMessage = Loc.T("クリップボードに画像または対応ファイルがありません。", "No supported image or file found in clipboard.");
        }
    }

    [RelayCommand]
    private async Task PickOutputFolderAsync()
    {
        if (_platform is null) return;
        string? folder = await _platform.PickSingleFolderAsync(Loc.T("出力先フォルダを選択", "Select Output Folder"));
        if (!string.IsNullOrWhiteSpace(folder))
        {
            OutputDirectory = folder;
        }
    }

    private bool CanStartCompression() => !IsRunning && Items.Count > 0;

    [RelayCommand(CanExecute = nameof(CanStartCompression))]
    private async Task StartCompressionAsync()
    {
        if (IsOutputFolderMode && string.IsNullOrWhiteSpace(OutputDirectory))
        {
            StatusMessage = Loc.T("出力先フォルダを指定してください。", "Please specify an output folder.");
            return;
        }

        List<QueueItemViewModel> targets = Items
            .Where(i => i.Status != QueueItemStatus.Processing)
            .ToList();

        if (targets.Count == 0)
        {
            return;
        }

        foreach (QueueItemViewModel item in targets)
        {
            item.Status = QueueItemStatus.Pending;
            item.ProgressPercent = 0;
            item.ErrorMessage = null;
        }

        CancelAndDispose(ref _batchCts);
        _batchCts = new CancellationTokenSource();
        _completedCount = 0;
        _batchTotalCount = targets.Count;
        IsBatchSummaryVisible = false;
        _lastBatchOpenTarget = null;
        OverallProgressPercent = 0;
        IsRunning = true;
        StatusMessage = Loc.T($"圧縮を実行中... (0 / {_batchTotalCount})", $"Compressing... (0 / {_batchTotalCount})");

        var compressionOptions = BuildCompressionOptions(forPreview: false);
        var outputOptions = BuildOutputOptions();
        int degree = SelectedParallelism.Degree;
        var batchSw = Stopwatch.StartNew();

        try
        {
            await _batchService.RunBatchAsync(
                targets.Select(t => t.Source).ToList(),
                compressionOptions,
                outputOptions,
                degree,
                onItemStarted: path => _dispatchToUi(() =>
                {
                    if (_itemLookup.TryGetValue(path, out var vm))
                    {
                        vm.MarkStarted();
                        UpdateFilterCounts();
                    }
                }),
                onItemProgress: prog => _dispatchToUi(() =>
                {
                    if (_itemLookup.TryGetValue(prog.SourcePath, out var vm))
                    {
                        vm.UpdateProgress(prog.Stage, prog.Percent);
                    }
                }),
                onItemCompleted: result => _dispatchToUi(() =>
                {
                    if (_itemLookup.TryGetValue(result.SourcePath, out var vm))
                    {
                        vm.ApplyResult(result);
                    }

                    _completedCount++;
                    OverallProgressPercent = _batchTotalCount > 0
                        ? (double)_completedCount / _batchTotalCount * 100.0
                        : 100.0;
                    StatusMessage = Loc.T($"圧縮を実行中... ({_completedCount} / {_batchTotalCount})", $"Compressing... ({_completedCount} / {_batchTotalCount})");
                    UpdateSummary();
                    UpdateFilterCounts();
                    if (SelectedFilterIndex != 0)
                    {
                        RebuildFilteredItems();
                    }
                }),
                cancellationToken: _batchCts.Token);

            batchSw.Stop();
            StatusMessage = Loc.T($"完了: {_completedCount} / {_batchTotalCount} 件を処理しました。", $"Done: processed {_completedCount} / {_batchTotalCount} item(s).");
            PopulateBatchSummary(targets, batchSw.Elapsed);
        }
        catch (OperationCanceledException)
        {
            batchSw.Stop();
            foreach (QueueItemViewModel vm in targets.Where(t => t.Status is QueueItemStatus.Pending or QueueItemStatus.Processing))
            {
                vm.Status = QueueItemStatus.Cancelled;
            }

            StatusMessage = Loc.T("圧縮処理をキャンセルしました。", "Compression cancelled.");
        }
        finally
        {
            IsRunning = false;
            UpdateSummary();
            UpdateFilterCounts();
            RebuildFilteredItems();
        }
    }

    private void PopulateBatchSummary(IReadOnlyList<QueueItemViewModel> targets, TimeSpan elapsed)
    {
        var processed = targets
            .Where(t => t.Status is QueueItemStatus.Succeeded or QueueItemStatus.FallbackLossless or QueueItemStatus.FallbackOriginal)
            .ToList();
        if (processed.Count == 0)
        {
            return;
        }

        long origSum = processed.Sum(i => i.OriginalBytes);
        long outSum = processed.Sum(i => i.OutputBytes ?? i.OriginalBytes);
        int errorCount = targets.Count(t => t.Status == QueueItemStatus.Error);

        _lastBatchStats = (processed.Count, origSum, outSum, elapsed, errorCount, _completedCount, _batchTotalCount);
        RefreshBatchSummaryLocalization();

        _lastBatchOpenTarget = IsOutputFolderMode && !string.IsNullOrWhiteSpace(OutputDirectory)
            ? OutputDirectory
            : processed.Select(p => p.OutputPath).FirstOrDefault(p => !string.IsNullOrWhiteSpace(p) && File.Exists(p));

        IsBatchSummaryVisible = true;
    }

    private void RefreshBatchSummaryLocalization()
    {
        if (_lastBatchStats is not { } st)
        {
            return;
        }

        long saved = Math.Max(0, st.OrigSum - st.OutSum);
        string pct = FormattingHelper.FormatSavingsPercent(st.OrigSum, st.OutSum);
        BatchSummaryHeadline = Loc.T(
            $"圧縮完了: {st.ProcessedCount} 件 ({FormattingHelper.FormatBytes(st.OrigSum)} → {FormattingHelper.FormatBytes(st.OutSum)} / {pct})",
            $"Completed: {st.ProcessedCount} file(s) ({FormattingHelper.FormatBytes(st.OrigSum)} → {FormattingHelper.FormatBytes(st.OutSum)} / {pct})");
        BatchSummaryDetail = Loc.T(
            $"{FormattingHelper.FormatBytes(saved)} 削減 · 所要 {st.Elapsed.TotalSeconds:0.0} 秒" + (st.ErrorCount > 0 ? $" · エラー {st.ErrorCount} 件" : string.Empty),
            $"Saved {FormattingHelper.FormatBytes(saved)} · {st.Elapsed.TotalSeconds:0.0}s" + (st.ErrorCount > 0 ? $" · {st.ErrorCount} error(s)" : string.Empty));
    }

    [RelayCommand(CanExecute = nameof(IsRunning))]
    private void CancelCompression()
    {
        _batchCts?.Cancel();
        StatusMessage = Loc.T("キャンセル要求を送信中...", "Cancelling...");
    }

    private bool CanClearAll() => !IsRunning && Items.Count > 0;

    [RelayCommand(CanExecute = nameof(CanClearAll))]
    private void ClearAll()
    {
        _thumbCts.Cancel();
        _thumbCts.Dispose();
        _thumbCts = new CancellationTokenSource();

        foreach (QueueItemViewModel item in Items)
        {
            item.Dispose();
        }

        Items.Clear();
        FilteredItems.Clear();
        _itemLookup.Clear();
        SelectedItem = null;
        IsBatchSummaryVisible = false;
        _lastBatchStats = null;
        _lastBatchOpenTarget = null;
        OverallProgressPercent = 0;
        NotifyQueueCountsChanged();
        UpdateSummary();
        StatusMessage = Loc.T("キューをクリアしました。", "Queue cleared.");
    }

    [RelayCommand]
    private void ClearCompleted()
    {
        if (IsRunning) return;

        var completed = Items.Where(i => i.IsCompleted).ToList();
        foreach (var item in completed)
        {
            Items.Remove(item);
            _itemLookup.Remove(item.FullPath);
            if (ReferenceEquals(SelectedItem, item))
            {
                SelectedItem = null;
            }
            item.Dispose();
        }

        if (SelectedItem is null && Items.Count > 0)
        {
            SelectedItem = Items[0];
        }

        if (Items.Count == 0)
        {
            IsBatchSummaryVisible = false;
        }

        NotifyQueueCountsChanged();
        RebuildFilteredItems();
        UpdateSummary();
    }

    [RelayCommand]
    private void RemoveItem(QueueItemViewModel? item)
    {
        if (IsRunning || item is null) return;

        int oldIndex = Items.IndexOf(item);
        Items.Remove(item);
        FilteredItems.Remove(item);
        _itemLookup.Remove(item.FullPath);
        item.Dispose();

        if (ReferenceEquals(SelectedItem, item))
        {
            SelectedItem = Items.Count > 0
                ? Items[Math.Clamp(oldIndex, 0, Items.Count - 1)]
                : null;
        }

        if (Items.Count == 0)
        {
            IsBatchSummaryVisible = false;
        }

        NotifyQueueCountsChanged();
        UpdateSummary();
    }

    [RelayCommand]
    private void OpenOutputLocation(QueueItemViewModel? item)
    {
        if (_platform is null || item is null) return;
        string target = !string.IsNullOrWhiteSpace(item.OutputPath) && File.Exists(item.OutputPath)
            ? item.OutputPath
            : item.FullPath;
        _platform.OpenFolderInExplorer(target);
    }

    private CompressionOptions BuildCompressionOptions(bool forPreview = false)
    {
        NativeMetadataPolicy policy = SelectedMetadataPolicyIndex switch
        {
            1 => NativeMetadataPolicy.StripAll,
            2 => NativeMetadataPolicy.KeepAllSafe,
            _ => NativeMetadataPolicy.KeepColorProfile,
        };

        bool formatAutoSelect = SelectedOutputFormatIndex == 5;
        NativeImageFormat outFmt = SelectedOutputFormatIndex switch
        {
            1 => NativeImageFormat.Png,
            2 => NativeImageFormat.Jpeg,
            3 => NativeImageFormat.WebP,
            4 => NativeImageFormat.Tiff,
            _ => NativeImageFormat.Auto,
        };

        bool useSmart = SmartEnabled || formatAutoSelect;

        return new CompressionOptions
        {
            OutputFormat = outFmt,
            MetadataPolicy = policy,
            FallbackIfLarger = KeepOriginalIfLarger,
            LossyEnabled = LossyEnabled,
            OptimizationLevel = (byte)Math.Clamp((int)Math.Round(OptimizationLevel), 0, 6),
            ZopfliEnabled = ZopfliEnabled,
            MaxColors = (ushort)Math.Clamp((int)Math.Round(MaxColors), 2, 256),
            DitheringLevel = (float)Math.Clamp(DitheringPercent / 100.0, 0.0, 1.0),
            JpegQuality = (float)Math.Clamp(JpegQuality, 1.0, 100.0),
            JpegProgressive = JpegProgressive,
            JpegChromaSubsampling = (byte)Math.Clamp(SelectedJpegSubsamplingIndex, 0, 2),
            JpegOptimizeCoding = true,
            WebPLossless = WebPLossless,
            WebPQuality = (float)Math.Clamp(WebPQuality, 0.0, 100.0),
            WebPMethod = (byte)Math.Clamp((int)Math.Round(WebPMethod), 0, 6),
            TiffCompression = (byte)Math.Clamp(SelectedTiffCompressionIndex, 0, 3),
            TiffDeflateLevel = ZopfliEnabled ? (byte)9 : (byte)6,
            SmartMode = useSmart
                ? (forPreview ? NativeSmartMode.FastPreview : NativeSmartMode.Accurate)
                : NativeSmartMode.Off,
            ComputeMetric = forPreview || useSmart,
            TextGuard = (NativeTextGuardMode)Math.Clamp(SelectedTextGuardIndex, 0, 2),
            FormatAutoSelect = formatAutoSelect,
            TargetSsim2 = (float)Math.Clamp(TargetSsim2, 50.0, 98.0),
        };
    }

    private OutputOptions BuildOutputOptions() => new()
    {
        Mode = (OutputMode)Math.Clamp(SelectedOutputModeIndex, 0, 2),
        OutputDirectory = OutputDirectory,
        PreserveFolderStructure = PreserveFolderStructure,
        Suffix = string.IsNullOrWhiteSpace(OutputSuffix) ? "_min" : OutputSuffix.Trim(),
        BackupToRecycleBin = BackupToRecycleBin,
        PreserveTimestamps = PreserveTimestamps,
        KeepOriginalIfLarger = KeepOriginalIfLarger,
    };

    private void NotifyQueueCountsChanged()
    {
        OnPropertyChanged(nameof(HasItems));
        OnPropertyChanged(nameof(IsEmpty));
        OnPropertyChanged(nameof(IsPreviewVisible));
        UpdateFilterCounts();
        StartCompressionCommand.NotifyCanExecuteChanged();
        ClearAllCommand.NotifyCanExecuteChanged();
    }

    private void UpdateFilterCounts()
    {
        string[] nextLabels;
        if (Items.Count == 0)
        {
            nextLabels =
            [
                Loc.T("すべて", "All"),
                Loc.T("待機・処理中", "Pending"),
                Loc.T("圧縮完了", "Done"),
                Loc.T("元を維持", "Kept Orig"),
                Loc.T("エラー・中断", "Errors"),
            ];
        }
        else
        {
            int pending = 0;
            int succeeded = 0;
            int fallback = 0;
            int error = 0;

            foreach (QueueItemViewModel item in Items)
            {
                switch (item.Status)
                {
                    case QueueItemStatus.Pending or QueueItemStatus.Processing:
                        pending++;
                        break;
                    case QueueItemStatus.Succeeded or QueueItemStatus.FallbackLossless:
                        succeeded++;
                        break;
                    case QueueItemStatus.FallbackOriginal:
                        fallback++;
                        break;
                    case QueueItemStatus.Error or QueueItemStatus.Cancelled:
                        error++;
                        break;
                }
            }

            nextLabels =
            [
                Loc.T($"すべて ({Items.Count})", $"All ({Items.Count})"),
                Loc.T($"待機・処理中 ({pending})", $"Pending ({pending})"),
                Loc.T($"圧縮完了 ({succeeded})", $"Done ({succeeded})"),
                Loc.T($"元を維持 ({fallback})", $"Kept Orig ({fallback})"),
                Loc.T($"エラー・中断 ({error})", $"Errors ({error})"),
            ];
        }

        int savedFilter = Math.Clamp(SelectedFilterIndex, 0, 4);
        FilterLabels = nextLabels;
        _updatingFilters = true;
        try
        {
            OnPropertyChanged(nameof(FilterLabels));
            SelectedFilterIndex = savedFilter;
            OnPropertyChanged(nameof(SelectedFilterIndex));
        }
        finally
        {
            _updatingFilters = false;
        }
    }

    private void RebuildFilteredItems()
    {
        var filter = (QueueFilterKind)Math.Clamp(SelectedFilterIndex, 0, 4);
        var nextItems = new List<QueueItemViewModel>(Items.Count);

        foreach (QueueItemViewModel item in Items)
        {
            bool match = filter switch
            {
                QueueFilterKind.All => true,
                QueueFilterKind.Pending => item.Status is QueueItemStatus.Pending or QueueItemStatus.Processing,
                QueueFilterKind.Succeeded => item.Status is QueueItemStatus.Succeeded or QueueItemStatus.FallbackLossless,
                QueueFilterKind.Fallback => item.Status == QueueItemStatus.FallbackOriginal,
                QueueFilterKind.Error => item.Status is QueueItemStatus.Error or QueueItemStatus.Cancelled,
                _ => true,
            };

            if (match)
            {
                nextItems.Add(item);
            }
        }

        if (FilteredItems.Count == nextItems.Count && FilteredItems.SequenceEqual(nextItems))
        {
            return;
        }

        QueueItemViewModel? prevSelected = SelectedItem;
        FilteredItems.Clear();
        foreach (QueueItemViewModel item in nextItems)
        {
            FilteredItems.Add(item);
        }

        if (prevSelected is not null && FilteredItems.Contains(prevSelected))
        {
            SelectedItem = prevSelected;
        }
        else if (SelectedItem is null && FilteredItems.Count > 0)
        {
            SelectedItem = FilteredItems[0];
        }
    }

    private void UpdateSummary()
    {
        if (Items.Count == 0)
        {
            TotalSummaryText = Loc.T("ファイルなし", "No files");
            return;
        }

        long totalOrig = Items.Sum(i => i.OriginalBytes);
        var finished = Items.Where(i => i.OutputBytes.HasValue).ToList();
        if (finished.Count == 0)
        {
            TotalSummaryText = Loc.T(
                $"合計 {Items.Count} 件 ({FormattingHelper.FormatBytes(totalOrig)})",
                $"{Items.Count} file(s) ({FormattingHelper.FormatBytes(totalOrig)})");
            return;
        }

        long processedOrig = finished.Sum(i => i.OriginalBytes);
        long processedOut = finished.Sum(i => i.OutputBytes!.Value);
        string pct = FormattingHelper.FormatSavingsPercent(processedOrig, processedOut);
        TotalSummaryText = Loc.T(
            $"合計 {Items.Count} 件 | 完了 {finished.Count} 件: {FormattingHelper.FormatBytes(processedOrig)} → {FormattingHelper.FormatBytes(processedOut)} ({pct})",
            $"{Items.Count} file(s) | {finished.Count} done: {FormattingHelper.FormatBytes(processedOrig)} → {FormattingHelper.FormatBytes(processedOut)} ({pct})");
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;

        AppStrings.Current.LanguageChanged -= OnLanguageChanged;

        try { _thumbCts.Cancel(); } catch (ObjectDisposedException) { }
        _thumbCts.Dispose();
        _thumbGate.Dispose();

        foreach (QueueItemViewModel item in Items)
        {
            item.Dispose();
        }

        CancelAndDispose(ref _previewCts);
        CancelAndDispose(ref _batchCts);
        ClearPreviewBitmaps();
    }

    private static void CancelAndDispose(ref CancellationTokenSource? cts)
    {
        CancellationTokenSource? current = Interlocked.Exchange(ref cts, null);
        if (current is null)
        {
            return;
        }

        try
        {
            current.Cancel();
        }
        catch (ObjectDisposedException)
        {
            // Already disposed elsewhere.
        }
        finally
        {
            current.Dispose();
        }
    }
}
