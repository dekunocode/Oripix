using System.Collections.Concurrent;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Media;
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
    private CancellationTokenSource? _updateCts;
    private CancellationTokenSource _thumbCts = new();
    private readonly SemaphoreSlim _thumbGate = new(4, 4);
    private bool _applyingPreset;
    private bool _refreshingLocalization;
    private bool _updatingFilters;
    private bool _isInitializing = true;
    private UpdateReleaseInfo? _availableUpdate;
    private long _lastUpdateCheckEpoch;
    private Func<string>? _updateStatusFactory;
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
    private Func<string>? _statusMessageFactory;
    private uint? _nativeAbiVersion;
    private string? _nativeAbiError;

    public ObservableCollection<QueueItemViewModel> Items { get; } = [];
    public ObservableCollection<QueueItemViewModel> FilteredItems { get; } = [];

    public AppStrings Loc => AppStrings.Current;

    public FontFamily CurrentFontFamily => FontFamily.Parse(AppStrings.Current.FontFamilyName);

    public IReadOnlyList<LanguageOption> LanguageOptions { get; private set; } = AppStrings.Current.BuildLanguageOptions();

    public IReadOnlyList<CompressionPresetDefinition> Presets => CompressionPresetDefinition.All;

    public IReadOnlyList<PresetCardViewModel> PresetCards { get; } =
        CompressionPresetDefinition.Selectable.Select(d => new PresetCardViewModel(d)).ToList();

    public PresetCardViewModel HeroPresetCard => PresetCards[0];

    public IReadOnlyList<PresetCardViewModel> SecondaryPresetCards { get; }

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
    private LanguageOption _selectedLanguage;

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
    [NotifyPropertyChangedFor(nameof(OptimizationLevelLabel))]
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
        AppStrings.Current.Get("queue.filter.all"),
        AppStrings.Current.Get("queue.filter.pending"),
        AppStrings.Current.Get("queue.filter.done"),
        AppStrings.Current.Get("queue.filter.fallback"),
        AppStrings.Current.Get("queue.filter.error"),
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

    private const int ClearAllConfirmThreshold = 10;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartCompressionCommand))]
    [NotifyCanExecuteChangedFor(nameof(RecompressAllCommand))]
    [NotifyCanExecuteChangedFor(nameof(RecompressItemCommand))]
    [NotifyCanExecuteChangedFor(nameof(CancelCompressionCommand))]
    [NotifyCanExecuteChangedFor(nameof(ClearCompletedCommand))]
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
    [NotifyPropertyChangedFor(nameof(HasPreviewSecondaryMeta))]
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
    [NotifyPropertyChangedFor(nameof(HasPreviewSecondaryMeta))]
    private string _previewDetailText = string.Empty;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasPreviewSecondaryMeta))]
    private string _previewDecisionText = string.Empty;

    [ObservableProperty]
    private string _previewQualityBadgeText = string.Empty;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasPreviewSecondaryMeta))]
    private string _previewDiffText = string.Empty;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewZoomLabel))]
    [NotifyPropertyChangedFor(nameof(IsZoomFitActive))]
    [NotifyPropertyChangedFor(nameof(IsZoom100Active))]
    [NotifyPropertyChangedFor(nameof(IsZoom200Active))]
    [NotifyPropertyChangedFor(nameof(IsZoom400Active))]
    [NotifyPropertyChangedFor(nameof(IsCustomZoomVisible))]
    private double _previewZoomFactor = 1.0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PreviewZoomLabel))]
    [NotifyPropertyChangedFor(nameof(IsZoomFitActive))]
    [NotifyPropertyChangedFor(nameof(IsZoom100Active))]
    [NotifyPropertyChangedFor(nameof(IsZoom200Active))]
    [NotifyPropertyChangedFor(nameof(IsZoom400Active))]
    [NotifyPropertyChangedFor(nameof(IsCustomZoomVisible))]
    private bool _previewIsFitToView = true;

    [ObservableProperty]
    private bool _autoCheckUpdates = true;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(CheckForUpdatesCommand))]
    [NotifyCanExecuteChangedFor(nameof(UpdateToolbarActionCommand))]
    private bool _isCheckingForUpdates;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(CheckForUpdatesCommand))]
    [NotifyCanExecuteChangedFor(nameof(OpenUpdateDialogCommand))]
    [NotifyCanExecuteChangedFor(nameof(UpdateToolbarActionCommand))]
    private bool _isUpdating;

    [ObservableProperty]
    private bool _hasAvailableUpdate;

    [ObservableProperty]
    private string _updateBadgeText = string.Empty;

    [ObservableProperty]
    private string _updateBadgeTooltip = string.Empty;

    [ObservableProperty]
    private string _updateToolbarTooltip = string.Empty;

    [ObservableProperty]
    private string _updateStatusText = string.Empty;

    public string CurrentAppVersion => AppUpdater.GetCurrentAppVersion();

    public bool HasItems => Items.Count > 0;
    public bool IsEmpty => Items.Count == 0;
    public bool HasCompletedItems => Items.Any(i => i.IsCompleted);
    public bool IsPreviewVisible => IsPreviewOpen && HasItems;

    // Persisted window & splitter state (populated/applied by MainWindow)
    public double? SavedWindowWidth { get; set; }
    public double? SavedWindowHeight { get; set; }
    public bool SavedWindowMaximized { get; set; }
    public double SavedRightPanelWidth { get; set; } = AppSettingsService.DefaultRightPanelWidth;
    public double SavedPreviewSplitRatio { get; set; } = AppSettingsService.DefaultPreviewSplitRatio;
    public bool IsSimpleMode => !IsAdvancedMode;
    public bool IsManualLossyEditable => !SmartEnabled;
    public bool IsCustomPreset => SelectedPreset.Kind == PresetKind.Custom;
    public string SelectedPresetDisplayName => SelectedPreset.DisplayName;
    public bool IsTierNearLossless => TargetSsim2 >= 87.0;
    public bool IsTierRecommended => TargetSsim2 is >= 79.0 and < 87.0;
    public bool IsTierCompact => TargetSsim2 < 79.0;
    public string TargetSsim2Label => Loc.Format(
        "panel.target_label_format",
        TargetSsim2,
        TargetSsim2 >= 88.0
            ? Loc.Get("quality.tier_near_lossless")
            : TargetSsim2 >= 80.0
                ? Loc.Get("quality.tier_high")
                : Loc.Get("quality.tier_compact"));
    public string TargetSsim2ShortLabel => Loc.Format("panel.target_short", TargetSsim2);
    public string MaxColorsLabel => Loc.Format("format.max_colors_value", MaxColors);
    public string OptimizationLevelLabel => Loc.Format("format.oxipng_level_value", (int)Math.Round(OptimizationLevel));
    public string SmartModeHintText => SmartEnabled
        ? Loc.Get("panel.smart_hint_on")
        : Loc.Get("panel.smart_hint_off");
    public bool IsSameFolderMode => SelectedOutputModeIndex == (int)OutputMode.SameFolderWithSuffix;
    public bool IsOutputFolderMode => SelectedOutputModeIndex == (int)OutputMode.OutputFolder;
    public bool IsOverwriteMode => SelectedOutputModeIndex == (int)OutputMode.OverwriteOriginal;
    public CompareViewMode PreviewViewMode => (CompareViewMode)Math.Clamp(SelectedPreviewViewModeIndex, 0, 2);
    public PreviewBackdropMode PreviewBackdrop => (PreviewBackdropMode)Math.Clamp(SelectedPreviewBackdropIndex, 0, 3);
    public bool IsDiffMode => PreviewViewMode == CompareViewMode.Diff;
    public bool HasPreviewSecondaryMeta =>
        !string.IsNullOrEmpty(PreviewDetailText)
        || !string.IsNullOrEmpty(PreviewDecisionText)
        || (IsDiffMode && !string.IsNullOrEmpty(PreviewDiffText));
    public bool IsZoomFitActive => PreviewIsFitToView;
    public bool IsZoom100Active => !PreviewIsFitToView && Math.Abs(PreviewZoomFactor - 1.0) < 0.01;
    public bool IsZoom200Active => !PreviewIsFitToView && Math.Abs(PreviewZoomFactor - 2.0) < 0.01;
    public bool IsZoom400Active => !PreviewIsFitToView && Math.Abs(PreviewZoomFactor - 4.0) < 0.01;
    public bool IsCustomZoomVisible => !IsZoomFitActive && !IsZoom100Active && !IsZoom200Active && !IsZoom400Active;
    public string PreviewZoomLabel => PreviewIsFitToView ? Loc.ZoomFitButton : $"{PreviewZoomFactor * 100.0:0}%";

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
        SecondaryPresetCards = PresetCards.Skip(1).ToList();
        _selectedParallelism = ParallelismOptions[0];
        _selectedLanguage = LanguageOptions[0];

        AppStrings.Current.LanguageChanged += OnLanguageChanged;
        LoadSettings();
        _isInitializing = false;
        RefreshEngineBadge();
        RefreshUpdateLocalization();

        if (_platform is not null)
        {
            _ = Task.Run(() => TempFileCleanupService.CleanupDefaultTempFiles(
                clipboardMaxAge: TimeSpan.FromHours(12),
                clipboardOutMaxAge: TimeSpan.FromHours(12)));
        }
    }

    private void SetStatus(Func<string> factory)
    {
        _statusMessageFactory = factory;
        StatusMessage = factory();
    }

    private static IReadOnlyList<string> BuildTextGuardLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.text_guard.auto"),
            loc.Get("option.text_guard.force_on"),
            loc.Get("option.text_guard.off"),
        ];
    }

    private static IReadOnlyList<string> BuildOutputFormatLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.output_format.auto"),
            loc.Get("option.output_format.png"),
            loc.Get("option.output_format.jpeg"),
            loc.Get("option.output_format.webp"),
            loc.Get("option.output_format.tiff"),
            loc.Get("option.output_format.best_auto"),
        ];
    }

    private static IReadOnlyList<string> BuildJpegSubsamplingLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.jpeg_subsampling.420"),
            loc.Get("option.jpeg_subsampling.422"),
            loc.Get("option.jpeg_subsampling.444"),
        ];
    }

    private static IReadOnlyList<string> BuildTiffCompressionLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.tiff_compression.deflate"),
            loc.Get("option.tiff_compression.lzw"),
            loc.Get("option.tiff_compression.packbits"),
            loc.Get("option.tiff_compression.none"),
        ];
    }

    private static IReadOnlyList<string> BuildMetadataPolicyLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.metadata.color_only"),
            loc.Get("option.metadata.strip_all"),
            loc.Get("option.metadata.keep_safe"),
        ];
    }

    private static IReadOnlyList<string> BuildOutputModeLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("option.output_mode.same_folder"),
            loc.Get("option.output_mode.custom_folder"),
            loc.Get("option.output_mode.overwrite"),
        ];
    }

    private static IReadOnlyList<string> BuildPreviewViewModeLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("preview.mode.split"),
            loc.Get("preview.mode.side_by_side"),
            loc.Get("preview.mode.diff"),
        ];
    }

    private static IReadOnlyList<string> BuildPreviewBackdropLabels()
    {
        AppStrings loc = AppStrings.Current;
        return
        [
            loc.Get("preview.backdrop.checkerboard"),
            loc.Get("preview.backdrop.white"),
            loc.Get("preview.backdrop.black"),
            loc.Get("preview.backdrop.chroma_green"),
        ];
    }

    private static IReadOnlyList<ParallelismOption> BuildParallelismOptions()
    {
        AppStrings loc = AppStrings.Current;
        int auto = BatchCompressionService.DefaultDegreeOfParallelism;
        int cpu = Environment.ProcessorCount;
        var list = new List<ParallelismOption>
        {
            new(loc.Format("option.parallelism.auto", auto), 0),
            new(loc.Get("option.parallelism.single"), 1),
        };

        foreach (int n in new[] { 2, 4, 8 })
        {
            if (n <= cpu && n != auto)
            {
                list.Add(new(loc.Format("option.parallelism.threads", n), n));
            }
        }

        if (cpu > 1)
        {
            list.Add(new(loc.Format("option.parallelism.max", cpu), cpu));
        }

        return list;
    }

    private void RebuildLocalizedLists(int parallelismDegree, AppLanguage preferredLanguage)
    {
        LanguageOptions = AppStrings.Current.BuildLanguageOptions();
        TextGuardLabels = BuildTextGuardLabels();
        OutputFormatLabels = BuildOutputFormatLabels();
        JpegSubsamplingLabels = BuildJpegSubsamplingLabels();
        TiffCompressionLabels = BuildTiffCompressionLabels();
        MetadataPolicyLabels = BuildMetadataPolicyLabels();
        OutputModeLabels = BuildOutputModeLabels();
        PreviewViewModeLabels = BuildPreviewViewModeLabels();
        PreviewBackdropLabels = BuildPreviewBackdropLabels();
        ParallelismOptions = BuildParallelismOptions();

        OnPropertyChanged(nameof(LanguageOptions));
        OnPropertyChanged(nameof(TextGuardLabels));
        OnPropertyChanged(nameof(OutputFormatLabels));
        OnPropertyChanged(nameof(JpegSubsamplingLabels));
        OnPropertyChanged(nameof(TiffCompressionLabels));
        OnPropertyChanged(nameof(MetadataPolicyLabels));
        OnPropertyChanged(nameof(OutputModeLabels));
        OnPropertyChanged(nameof(PreviewViewModeLabels));
        OnPropertyChanged(nameof(PreviewBackdropLabels));
        OnPropertyChanged(nameof(ParallelismOptions));

        SelectedLanguage = LanguageOptions.FirstOrDefault(l => l.Language == preferredLanguage)
            ?? LanguageOptions[0];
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
        AppLanguage savedLanguage = AppStrings.Current.Preference;

        _refreshingLocalization = true;
        try
        {
            RebuildLocalizedLists(savedDegree, savedLanguage);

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
        OnPropertyChanged(nameof(CurrentFontFamily));
        OnPropertyChanged(nameof(SelectedPreset));
        OnPropertyChanged(nameof(SelectedPresetDisplayName));
        OnPropertyChanged(nameof(TargetSsim2Label));
        OnPropertyChanged(nameof(TargetSsim2ShortLabel));
        OnPropertyChanged(nameof(MaxColorsLabel));
        OnPropertyChanged(nameof(OptimizationLevelLabel));
        OnPropertyChanged(nameof(SmartModeHintText));
        OnPropertyChanged(nameof(PreviewZoomLabel));

        UpdateFilterCounts();
        UpdateSummary();
        UpdateEngineBadgeText();
        RefreshUpdateLocalization();

        if (IsBatchSummaryVisible && _lastBatchStats.HasValue)
        {
            RefreshBatchSummaryLocalization();
        }

        foreach (QueueItemViewModel item in Items)
        {
            item.RefreshLocalization();
        }

        if (_statusMessageFactory is not null)
        {
            StatusMessage = _statusMessageFactory();
        }

        if (SelectedItem is null)
        {
            PreviewBeforeLabel = Loc.Get("preview.before_default");
            PreviewAfterLabel = Loc.Get("preview.after_default");
            PreviewComputingText = Loc.Get("preview.computing");
            PreviewStatusText = Loc.Get("preview.select_prompt");
            PreviewDetailText = string.Empty;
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
            AppStrings.Current.SetLanguage(s.Language);
            RebuildLocalizedLists(s.ParallelismDegree, AppStrings.Current.Preference);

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
            SavedWindowWidth = s.WindowWidth;
            SavedWindowHeight = s.WindowHeight;
            SavedWindowMaximized = s.WindowMaximized;
            SavedRightPanelWidth = s.RightPanelWidth;
            SavedPreviewSplitRatio = s.PreviewSplitRatio;
            AutoCheckUpdates = s.AutoCheckUpdates;
            _lastUpdateCheckEpoch = s.LastUpdateCheckEpoch;

            SetStatus(() => Loc.Get("status.ready"));
            TotalSummaryText = Loc.Get("bottom.no_files");
            PreviewBeforeLabel = Loc.Get("preview.before_default");
            PreviewAfterLabel = Loc.Get("preview.after_default");
            PreviewComputingText = Loc.Get("preview.computing");
            PreviewStatusText = Loc.Get("preview.select_prompt");
            PreviewDetailText = string.Empty;
            UpdateFilterCounts();
            OnPropertyChanged(nameof(CurrentFontFamily));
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
            Language = SelectedLanguage.Language,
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
            WindowWidth = SavedWindowWidth,
            WindowHeight = SavedWindowHeight,
            WindowMaximized = SavedWindowMaximized,
            RightPanelWidth = SavedRightPanelWidth,
            PreviewSplitRatio = SavedPreviewSplitRatio,
            AutoCheckUpdates = AutoCheckUpdates,
            LastUpdateCheckEpoch = _lastUpdateCheckEpoch,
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
            _nativeAbiVersion = OripixNativeEngine.GetAbiVersion();
            _nativeAbiError = null;
        }
        catch (Exception ex)
        {
            _nativeAbiVersion = null;
            _nativeAbiError = ex.Message;
        }

        UpdateEngineBadgeText();
    }

    private void UpdateEngineBadgeText()
    {
        if (_nativeAbiVersion is uint abi)
        {
            EngineBadgeText = Loc.Format("toolbar.engine_badge", abi);
        }
        else if (!string.IsNullOrEmpty(_nativeAbiError))
        {
            EngineBadgeText = Loc.Format("toolbar.engine_error", _nativeAbiError);
        }
    }

    partial void OnSelectedLanguageChanged(LanguageOption value)
    {
        if (_isInitializing || _refreshingLocalization || value is null)
        {
            return;
        }

        AppStrings.Current.SetLanguage(value.Language);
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
            PreviewStatusText = Loc.Get("preview.select_prompt");
            PreviewDetailText = string.Empty;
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
            ? Loc.Get("preview.searching")
            : Loc.Get("preview.computing");
        PreviewStatusText = SmartEnabled
            ? Loc.Format("preview.searching_file", target.FileName)
            : Loc.Format("preview.computing_file", target.FileName);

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
                        suggestionText = Loc.Format(
                            "preview.suggest_webp",
                            FormattingHelper.FormatBytes(saved),
                            pct);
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

                    PreviewBeforeLabel = Loc.Format("preview.before_with_size", FormattingHelper.FormatBytes(sourceBytes.Length));

                    if (compressed.Status == NativeStatusCode.FallbackOriginal)
                    {
                        PreviewAfterLabel = Loc.Format("preview.after_kept_orig", FormattingHelper.FormatBytes(sourceBytes.Length));
                        PreviewQualityBadgeText = Loc.Get("quality.lossless_100");
                        PreviewDecisionText = compressed.DecisionFlags.HasFlag(NativeDecisionFlags.SmartUsed)
                            ? Loc.Get("preview.already_optimal")
                            : string.Empty;
                        PreviewStatusText = Loc.Format("preview.status_kept_orig", FormattingHelper.FormatBytes(sourceBytes.Length));
                        PreviewDetailText = Loc.Format("preview.status_elapsed_only", sw.ElapsedMilliseconds);
                    }
                    else if (compressed.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless)
                    {
                        string pct = FormattingHelper.FormatSavingsPercent(sourceBytes.Length, afterBytes.Length);
                        string fmtName = compressed.DetectedFormat == NativeImageFormat.Auto
                            ? string.Empty
                            : compressed.DetectedFormat.ToString().ToUpperInvariant();
                        string colorInfo = compressed.OutputColorType == NativeColorType.Indexed && compressed.PaletteColors > 0
                            ? Loc.Format("preview.color_indexed_short", fmtName, compressed.PaletteColors)
                            : $"{fmtName} / {compressed.OutputColorType}";
                        string tag = compressed.Status == NativeStatusCode.FallbackLossless
                            ? Loc.Get("preview.apng_lossless")
                            : fmtName;
                        string decision = FormattingHelper.FormatDecisionSummary(
                            compressed.DetectedFormat,
                            compressed.SelectedQuality,
                            compressed.SelectedColors,
                            compressed.PaletteColors,
                            compressed.DecisionFlags,
                            includePrefix: true);
                        string decisionBody = FormattingHelper.FormatDecisionSummary(
                            compressed.DetectedFormat,
                            compressed.SelectedQuality,
                            compressed.SelectedColors,
                            compressed.PaletteColors,
                            compressed.DecisionFlags,
                            includePrefix: false);
                        string labelPrefix = !string.IsNullOrEmpty(decisionBody) ? decisionBody : tag;

                        PreviewAfterLabel = $"{labelPrefix} ({FormattingHelper.FormatBytes(afterBytes.Length)} / {pct})";
                        PreviewQualityBadgeText = compressed.AchievedSsim2 is float ssim2
                            ? FormattingHelper.FormatPerceptualQualityLabel(ssim2)
                            : string.Empty;
                        PreviewDecisionText = decision;
                        PreviewStatusText = Loc.Format(
                            "preview.status_estimate",
                            FormattingHelper.FormatBytes(sourceBytes.Length),
                            FormattingHelper.FormatBytes(afterBytes.Length),
                            pct);
                        PreviewDetailText = Loc.Format("preview.status_detail", colorInfo, sw.ElapsedMilliseconds);
                    }
                    else
                    {
                        PreviewAfterLabel = Loc.Get("preview.after_error");
                        PreviewQualityBadgeText = string.Empty;
                        PreviewDecisionText = string.Empty;
                        PreviewDetailText = string.Empty;
                        string localizedErr = FormattingHelper.FormatErrorMessage(compressed.Status, null, compressed.ErrorMessage);
                        PreviewStatusText = Loc.Format("preview.failed", localizedErr);
                    }

                    PreviewDiffText = diffResult is not null
                        ? Loc.Format(
                            "preview.diff_metrics",
                            diffResult.Metrics.ChangedPixelPercent,
                            diffResult.Metrics.MaxChannelDelta)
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
                        PreviewStatusText = Loc.Format("preview.error", ex.Message);
                        PreviewDetailText = string.Empty;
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
                    PreviewDiffText = Loc.Format(
                        "preview.diff_metrics",
                        diff.Metrics.ChangedPixelPercent,
                        diff.Metrics.MaxChannelDelta);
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
            long? copiedBytes = _lastPreviewBytes?.Length;
            SetStatus(() => copiedBytes is long bytes
                ? Loc.Format("status.copied_clipboard_with_size", FormattingHelper.FormatBytes(bytes))
                : Loc.Get("status.copied_clipboard"));
        }
        else
        {
            SetStatus(() => Loc.Get("status.copy_failed"));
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
            SetStatus(() => Loc.Get("status.no_new_images"));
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

        int addedCount = discovered.Count;
        SetStatus(() => Loc.Format("status.added_images", addedCount));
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
            SetStatus(() => Loc.Get("status.clipboard_empty"));
        }
    }

    [RelayCommand]
    private async Task PickOutputFolderAsync()
    {
        if (_platform is null) return;
        string? folder = await _platform.PickSingleFolderAsync(Loc.Get("dialog.select_output_folder_title"));
        if (!string.IsNullOrWhiteSpace(folder))
        {
            OutputDirectory = folder;
        }
    }

    private bool CanStartCompression() => !IsRunning && Items.Count > 0;

    [RelayCommand(CanExecute = nameof(CanStartCompression))]
    private async Task StartCompressionAsync()
    {
        List<QueueItemViewModel> targets = Items
            .Where(i => i.NeedsCompression)
            .ToList();

        if (targets.Count == 0)
        {
            SetStatus(() => Loc.Get("status.all_already_compressed"));
            return;
        }

        await RunCompressionTargetsAsync(targets);
    }

    private bool CanRecompressAll() => !IsRunning && Items.Count > 0;

    [RelayCommand(CanExecute = nameof(CanRecompressAll))]
    private async Task RecompressAllAsync()
    {
        List<QueueItemViewModel> targets = Items
            .Where(i => i.Status != QueueItemStatus.Processing)
            .ToList();

        if (targets.Count == 0)
        {
            return;
        }

        await RunCompressionTargetsAsync(targets);
    }

    private bool CanRecompressItem(QueueItemViewModel? item) => !IsRunning && item is not null;

    [RelayCommand(CanExecute = nameof(CanRecompressItem))]
    private async Task RecompressItemAsync(QueueItemViewModel? item)
    {
        if (IsRunning || item is null)
        {
            return;
        }

        await RunCompressionTargetsAsync([item]);
    }

    private async Task RunCompressionTargetsAsync(List<QueueItemViewModel> targets)
    {
        if (IsOutputFolderMode && string.IsNullOrWhiteSpace(OutputDirectory))
        {
            SetStatus(() => Loc.Get("status.specify_output_folder"));
            return;
        }

        if (targets.Count == 0)
        {
            return;
        }

        if (IsOverwriteMode && !BackupToRecycleBin && _platform is not null)
        {
            bool confirmed = await _platform.ConfirmAsync(
                Loc.Get("confirm.overwrite_title"),
                Loc.Format("confirm.overwrite_message", targets.Count),
                Loc.Get("confirm.overwrite_confirm"),
                Loc.Get("confirm.cancel"),
                isDestructive: true);
            if (!confirmed)
            {
                return;
            }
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
        SetStatus(() => Loc.Format("status.compressing", _completedCount, _batchTotalCount));

        var compressionOptions = BuildCompressionOptions(forPreview: false);
        var outputOptions = BuildOutputOptions();
        int degree = SelectedParallelism.Degree;
        var batchSw = Stopwatch.StartNew();
        var completedResults = new ConcurrentDictionary<string, BatchItemResult>(StringComparer.OrdinalIgnoreCase);

        try
        {
            await _batchService.RunBatchAsync(
                targets.Select(t => t.Source).ToList(),
                compressionOptions,
                outputOptions,
                degree,
                onItemStarted: path => _dispatchToUi(() =>
                {
                    if (!IsRunning) return;
                    if (_itemLookup.TryGetValue(path, out var vm) && !completedResults.ContainsKey(path))
                    {
                        vm.MarkStarted();
                        UpdateFilterCounts();
                    }
                }),
                onItemProgress: prog => _dispatchToUi(() =>
                {
                    if (!IsRunning) return;
                    if (_itemLookup.TryGetValue(prog.SourcePath, out var vm) && !completedResults.ContainsKey(prog.SourcePath))
                    {
                        vm.UpdateProgress(prog.Stage, prog.Percent);
                    }
                }),
                onItemCompleted: result =>
                {
                    completedResults[result.SourcePath] = result;
                    _dispatchToUi(() =>
                    {
                        if (_itemLookup.TryGetValue(result.SourcePath, out var vm))
                        {
                            vm.ApplyResult(result);
                        }

                        if (!IsRunning) return;

                        _completedCount = completedResults.Count;
                        OverallProgressPercent = _batchTotalCount > 0
                            ? (double)_completedCount / _batchTotalCount * 100.0
                            : 100.0;
                        SetStatus(() => Loc.Format("status.compressing", _completedCount, _batchTotalCount));
                        UpdateSummary();
                        UpdateFilterCounts();
                        OnPropertyChanged(nameof(HasCompletedItems));
                        ClearCompletedCommand.NotifyCanExecuteChanged();
                        if (SelectedFilterIndex != 0)
                        {
                            RebuildFilteredItems();
                        }
                    });
                },
                cancellationToken: _batchCts.Token);

            // Ensure all completed item results are applied synchronously on the UI thread before summarizing.
            foreach ((string sourcePath, BatchItemResult res) in completedResults)
            {
                if (_itemLookup.TryGetValue(sourcePath, out var vm))
                {
                    vm.ApplyResult(res);
                }
            }

            _completedCount = completedResults.Count;
            OverallProgressPercent = 100.0;
            batchSw.Stop();
            int doneCount = _completedCount;
            int totalCount = _batchTotalCount;
            IsRunning = false;
            SetStatus(() => Loc.Format("status.done", doneCount, totalCount));
            PopulateBatchSummary(targets, batchSw.Elapsed);
        }
        catch (OperationCanceledException)
        {
            batchSw.Stop();
            foreach (QueueItemViewModel vm in targets.Where(t => t.Status is QueueItemStatus.Pending or QueueItemStatus.Processing))
            {
                vm.Status = QueueItemStatus.Cancelled;
            }

            SetStatus(() => Loc.Get("status.cancelled"));
        }
        finally
        {
            IsRunning = false;
            UpdateSummary();
            UpdateFilterCounts();
            RebuildFilteredItems();
            OnPropertyChanged(nameof(HasCompletedItems));
            ClearCompletedCommand.NotifyCanExecuteChanged();
            RecompressAllCommand.NotifyCanExecuteChanged();
            RecompressItemCommand.NotifyCanExecuteChanged();
        }
    }

    public async Task<bool> ConfirmCloseWhileRunningAsync()
    {
        if (!IsRunning)
        {
            return true;
        }

        if (_platform is null)
        {
            return true;
        }

        return await _platform.ConfirmAsync(
            Loc.Get("confirm.close_running_title"),
            Loc.Get("confirm.close_running_message"),
            Loc.Get("confirm.close_running_confirm"),
            Loc.Get("confirm.close_running_cancel"),
            isDestructive: true);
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
        BatchSummaryHeadline = Loc.Format(
            "batch.summary_headline",
            st.ProcessedCount,
            FormattingHelper.FormatBytes(st.OrigSum),
            FormattingHelper.FormatBytes(st.OutSum),
            pct);
        BatchSummaryDetail = st.ErrorCount > 0
            ? Loc.Format("batch.summary_detail_errors", FormattingHelper.FormatBytes(saved), st.Elapsed.TotalSeconds, st.ErrorCount)
            : Loc.Format("batch.summary_detail", FormattingHelper.FormatBytes(saved), st.Elapsed.TotalSeconds);
    }

    [RelayCommand(CanExecute = nameof(IsRunning))]
    private void CancelCompression()
    {
        _batchCts?.Cancel();
        SetStatus(() => Loc.Get("status.cancelling"));
    }

    private bool CanClearAll() => !IsRunning && Items.Count > 0;

    [RelayCommand(CanExecute = nameof(CanClearAll))]
    private async Task ClearAllAsync()
    {
        if (Items.Count >= ClearAllConfirmThreshold && _platform is not null)
        {
            bool confirmed = await _platform.ConfirmAsync(
                Loc.Get("confirm.clear_all_title"),
                Loc.Format("confirm.clear_all_message", Items.Count),
                Loc.Get("confirm.clear_all_confirm"),
                Loc.Get("confirm.cancel"),
                isDestructive: true);
            if (!confirmed)
            {
                return;
            }
        }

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
        SetStatus(() => Loc.Get("status.queue_cleared"));
    }

    private bool CanClearCompleted() => !IsRunning && Items.Any(i => i.IsCompleted);

    [RelayCommand(CanExecute = nameof(CanClearCompleted))]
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
    private void OpenOriginalLocation(QueueItemViewModel? item)
    {
        if (_platform is null || item is null) return;
        _platform.OpenFolderInExplorer(item.FullPath);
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

    [RelayCommand]
    private async Task CopyFilePathAsync(QueueItemViewModel? item)
    {
        if (_platform is null || item is null) return;
        string target = !string.IsNullOrWhiteSpace(item.OutputPath) && File.Exists(item.OutputPath)
            ? item.OutputPath
            : item.FullPath;
        if (await _platform.CopyTextToClipboardAsync(target))
        {
            SetStatus(() => Loc.Get("status.path_copied"));
        }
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
        OnPropertyChanged(nameof(HasCompletedItems));
        OnPropertyChanged(nameof(IsPreviewVisible));
        UpdateFilterCounts();
        StartCompressionCommand.NotifyCanExecuteChanged();
        RecompressAllCommand.NotifyCanExecuteChanged();
        RecompressItemCommand.NotifyCanExecuteChanged();
        ClearCompletedCommand.NotifyCanExecuteChanged();
        ClearAllCommand.NotifyCanExecuteChanged();
    }

    private void UpdateFilterCounts()
    {
        string[] nextLabels;
        if (Items.Count == 0)
        {
            nextLabels =
            [
                Loc.Get("queue.filter.all"),
                Loc.Get("queue.filter.pending"),
                Loc.Get("queue.filter.done"),
                Loc.Get("queue.filter.fallback"),
                Loc.Get("queue.filter.error"),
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
                Loc.Format("queue.filter.all_count", Items.Count),
                Loc.Format("queue.filter.pending_count", pending),
                Loc.Format("queue.filter.done_count", succeeded),
                Loc.Format("queue.filter.fallback_count", fallback),
                Loc.Format("queue.filter.error_count", error),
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
            TotalSummaryText = Loc.Get("bottom.no_files");
            return;
        }

        long totalOrig = Items.Sum(i => i.OriginalBytes);
        var finished = Items.Where(i => i.OutputBytes.HasValue).ToList();
        if (finished.Count == 0)
        {
            TotalSummaryText = Loc.Format("bottom.total_files", Items.Count, FormattingHelper.FormatBytes(totalOrig));
            return;
        }

        long processedOrig = finished.Sum(i => i.OriginalBytes);
        long processedOut = finished.Sum(i => i.OutputBytes!.Value);
        string pct = FormattingHelper.FormatSavingsPercent(processedOrig, processedOut);
        TotalSummaryText = Loc.Format(
            "bottom.total_files_done",
            Items.Count,
            finished.Count,
            FormattingHelper.FormatBytes(processedOrig),
            FormattingHelper.FormatBytes(processedOut),
            pct);
    }

    partial void OnAutoCheckUpdatesChanged(bool value)
    {
        if (_isInitializing || _refreshingLocalization)
        {
            return;
        }

        SaveSettings();
    }

    public void StartAutoUpdateCheckIfDue()
    {
        if (_disposed || _availableUpdate is not null || IsCheckingForUpdates || IsUpdating)
        {
            return;
        }

        if (!AppUpdater.ShouldRunAutoCheck(AutoCheckUpdates, _lastUpdateCheckEpoch))
        {
            return;
        }

        _ = RunUpdateCheckAsync(isManual: false);
    }

    public void SetSimulatedUpdateForQa(string version)
    {
        string normalized = version.Trim().TrimStart('v', 'V');
        if (string.IsNullOrWhiteSpace(normalized))
        {
            return;
        }

        ApplyAvailableUpdate(new UpdateReleaseInfo(
            TagName: $"v{normalized}",
            Version: normalized,
            DownloadUrl: AppUpdater.FallbackUrl,
            ChecksumUrl: null,
            AssetSha256Digest: null,
            ReleasePageUrl: AppUpdater.FallbackUrl,
            AssetSizeBytes: null,
            ReleaseNotes: string.Empty));
    }

    private bool CanCheckForUpdates() => !IsCheckingForUpdates && !IsUpdating;

    [RelayCommand(CanExecute = nameof(CanCheckForUpdates))]
    private async Task CheckForUpdatesAsync()
    {
        await RunUpdateCheckAsync(isManual: true);
    }

    private bool CanRunUpdateToolbarAction() => !IsCheckingForUpdates && !IsUpdating;

    [RelayCommand(CanExecute = nameof(CanRunUpdateToolbarAction))]
    private async Task UpdateToolbarActionAsync()
    {
        if (HasAvailableUpdate && _availableUpdate is not null)
        {
            await OpenUpdateDialogAsync();
            return;
        }

        await RunUpdateCheckAsync(isManual: true);
    }

    partial void OnIsCheckingForUpdatesChanged(bool value)
    {
        RefreshUpdateToolbarTooltip();
    }

    private bool CanOpenUpdateDialog() => HasAvailableUpdate && _availableUpdate is not null && !IsUpdating;

    [RelayCommand(CanExecute = nameof(CanOpenUpdateDialog))]
    private async Task OpenUpdateDialogAsync()
    {
        if (_availableUpdate is null || _platform is null || IsUpdating)
        {
            return;
        }

        UpdateReleaseInfo release = _availableUpdate;
        await _platform.ShowUpdateDialogAsync(
            CurrentAppVersion,
            release,
            isBusyChecker: () => IsRunning,
            applyUpdateAsync: async (progress, ct) =>
            {
                if (IsRunning)
                {
                    return new UpdateApplyResult(UpdateApplyOutcome.GuardedWhileBusy, AppUpdater.FallbackUrl);
                }

                IsUpdating = true;
                try
                {
                    return await AppUpdater.ApplySelfUpdateAsync(
                        release,
                        progress: progress,
                        cancellationToken: ct);
                }
                finally
                {
                    IsUpdating = false;
                }
            },
            openOfficialPage: url => AppUpdater.OpenFallbackPage(url),
            requestShutdown: () =>
            {
                SaveSettings();
                _platform.ShutdownApplication();
            });
    }

    private async Task RunUpdateCheckAsync(bool isManual)
    {
        if (_disposed || IsCheckingForUpdates || IsUpdating)
        {
            return;
        }

        CancelAndDispose(ref _updateCts);
        var cts = new CancellationTokenSource();
        _updateCts = cts;

        IsCheckingForUpdates = true;
        if (isManual)
        {
            SetUpdateStatus(() => Loc.Get("update.checking"));
        }

        try
        {
            TimeSpan timeout = isManual ? AppUpdater.ManualCheckTimeout : AppUpdater.StartupCheckTimeout;
            UpdateCheckResult result = await AppUpdater.CheckForUpdateAsync(
                CurrentAppVersion,
                timeout: timeout,
                cancellationToken: cts.Token);

            if (_disposed || cts.IsCancellationRequested)
            {
                return;
            }

            if (result.Status == UpdateCheckStatus.UpdateAvailable && result.Release is not null)
            {
                _lastUpdateCheckEpoch = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
                SaveSettings();
                ApplyAvailableUpdate(result.Release);
            }
            else if (result.Status == UpdateCheckStatus.UpToDate)
            {
                _lastUpdateCheckEpoch = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
                SaveSettings();
                if (isManual)
                {
                    string ver = CurrentAppVersion;
                    SetUpdateStatus(() => Loc.Format("update.up_to_date", ver));
                }
            }
            else if (isManual)
            {
                SetUpdateStatus(() => Loc.Get("update.check_failed"));
            }
        }
        catch
        {
            if (isManual && !_disposed)
            {
                SetUpdateStatus(() => Loc.Get("update.check_failed"));
            }
        }
        finally
        {
            if (!_disposed)
            {
                IsCheckingForUpdates = false;
            }
        }
    }

    private void ApplyAvailableUpdate(UpdateReleaseInfo release)
    {
        _availableUpdate = release;
        HasAvailableUpdate = true;
        UpdateBadgeText = Loc.Format("update.badge", release.Version);
        UpdateBadgeTooltip = Loc.Format("update.badge_tooltip", release.Version);
        SetUpdateStatus(() => Loc.Format("update.available_status", release.Version));
        RefreshUpdateToolbarTooltip();
        OpenUpdateDialogCommand.NotifyCanExecuteChanged();
        UpdateToolbarActionCommand.NotifyCanExecuteChanged();
    }

    private void SetUpdateStatus(Func<string> factory)
    {
        _updateStatusFactory = factory;
        UpdateStatusText = factory();
        RefreshUpdateToolbarTooltip();
    }

    private void RefreshUpdateLocalization()
    {
        if (_availableUpdate is not null)
        {
            UpdateBadgeText = Loc.Format("update.badge", _availableUpdate.Version);
            UpdateBadgeTooltip = Loc.Format("update.badge_tooltip", _availableUpdate.Version);
        }

        if (_updateStatusFactory is not null)
        {
            UpdateStatusText = _updateStatusFactory();
        }

        RefreshUpdateToolbarTooltip();
    }

    private void RefreshUpdateToolbarTooltip()
    {
        if (HasAvailableUpdate && _availableUpdate is not null)
        {
            UpdateToolbarTooltip = Loc.Format("update.badge_tooltip", _availableUpdate.Version);
            return;
        }

        if (IsCheckingForUpdates)
        {
            UpdateToolbarTooltip = Loc.Get("update.checking");
            return;
        }

        string baseLabel = Loc.Get("update.check_now_button");
        UpdateToolbarTooltip = string.IsNullOrWhiteSpace(UpdateStatusText)
            ? baseLabel
            : $"{baseLabel}\n{UpdateStatusText}";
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
        CancelAndDispose(ref _updateCts);
        ClearPreviewBitmaps();

        if (_platform is not null)
        {
            TempFileCleanupService.CleanupDirectory(
                Path.Combine(TempFileCleanupService.GetDefaultTempRoot(), "Clipboard"),
                TimeSpan.FromMinutes(10));
        }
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
