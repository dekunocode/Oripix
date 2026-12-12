using Avalonia.Media;
using Avalonia.Media.Imaging;
using CommunityToolkit.Mvvm.ComponentModel;
using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Services;

namespace Oripix.App.ViewModels;

public enum QueueItemStatus
{
    Pending,
    Processing,
    Succeeded,
    FallbackOriginal,
    FallbackLossless,
    Error,
    Cancelled,
}

public partial class QueueItemViewModel : ObservableObject, IDisposable
{
    private static readonly IBrush PendingBg = new SolidColorBrush(Color.Parse("#22888888"));
    private static readonly IBrush SuccessBg = new SolidColorBrush(Color.Parse("#2E107C10"));
    private static readonly IBrush WarningBg = new SolidColorBrush(Color.Parse("#33CA5010"));
    private static readonly IBrush ErrorBg = new SolidColorBrush(Color.Parse("#33D13438"));

    public DiscoveredImage Source { get; }

    public string FullPath => Source.FullPath;
    public string FileName => Path.GetFileName(Source.FullPath);
    public string DirectoryDisplay => Path.GetDirectoryName(Source.FullPath) ?? string.Empty;
    public long OriginalBytes => Source.OriginalSizeBytes;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsProcessing))]
    [NotifyPropertyChangedFor(nameof(IsCompleted))]
    [NotifyPropertyChangedFor(nameof(CanOpenOutput))]
    [NotifyPropertyChangedFor(nameof(HasOutputFile))]
    [NotifyPropertyChangedFor(nameof(StatusBadgeText))]
    [NotifyPropertyChangedFor(nameof(BadgeBackground))]
    [NotifyPropertyChangedFor(nameof(SizeSummaryText))]
    [NotifyPropertyChangedFor(nameof(SavingsText))]
    private QueueItemStatus _status = QueueItemStatus.Pending;

    [ObservableProperty]
    private byte _progressPercent;

    [ObservableProperty]
    private uint _progressStage;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(SizeSummaryText))]
    [NotifyPropertyChangedFor(nameof(SavingsText))]
    private long? _outputBytes;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanOpenOutput))]
    [NotifyPropertyChangedFor(nameof(HasOutputFile))]
    private string? _outputPath;

    [ObservableProperty]
    private Bitmap? _thumbnail;

    [ObservableProperty]
    private string _formatBadgeText;

    [ObservableProperty]
    private string _dimensionsText = "—";

    [ObservableProperty]
    private string _colorFlowText = string.Empty;

    [ObservableProperty]
    private string _decisionSummaryText = string.Empty;

    [ObservableProperty]
    private string? _errorMessage;

    private BatchItemResult? _lastResult;

    public QueueItemViewModel(DiscoveredImage source)
    {
        Source = source;
        _formatBadgeText = FormatShortLabel(FileDiscoveryService.GuessFormatFromExtension(source.FullPath));
    }

    public bool IsProcessing => Status == QueueItemStatus.Processing;
    public bool IsCompleted => Status is QueueItemStatus.Succeeded or QueueItemStatus.FallbackOriginal or QueueItemStatus.FallbackLossless;
    public bool NeedsCompression => Status is QueueItemStatus.Pending or QueueItemStatus.Error or QueueItemStatus.Cancelled;
    public bool HasOutputFile => !string.IsNullOrWhiteSpace(OutputPath) && File.Exists(OutputPath);
    public bool CanOpenOutput => !string.IsNullOrWhiteSpace(OutputPath) || File.Exists(FullPath);

    public string StatusBadgeText
    {
        get
        {
            AppStrings loc = AppStrings.Current;
            return Status switch
            {
                QueueItemStatus.Pending => loc.Get("queue.status.pending"),
                QueueItemStatus.Processing => ProgressStage switch
                {
                    2 => loc.Format("queue.status.searching", ProgressPercent),
                    3 => loc.Format("queue.status.optimizing", ProgressPercent),
                    _ => loc.Format("queue.status.compressing", ProgressPercent),
                },
                QueueItemStatus.Succeeded => loc.Get("queue.status.done"),
                QueueItemStatus.FallbackOriginal => loc.Get("queue.status.kept_orig"),
                QueueItemStatus.FallbackLossless => loc.Get("queue.status.apng_lossless"),
                QueueItemStatus.Cancelled => loc.Get("queue.status.cancelled"),
                QueueItemStatus.Error => loc.Get("queue.status.error"),
                _ => string.Empty,
            };
        }
    }

    public IBrush BadgeBackground => Status switch
    {
        QueueItemStatus.Processing => ResolveAccentTintBrush(),
        QueueItemStatus.Succeeded or QueueItemStatus.FallbackLossless => SuccessBg,
        QueueItemStatus.FallbackOriginal or QueueItemStatus.Cancelled => WarningBg,
        QueueItemStatus.Error => ErrorBg,
        _ => PendingBg,
    };

    private static IBrush ResolveAccentTintBrush()
    {
        if (Avalonia.Application.Current?.TryGetResource("AccentTintMediumBrush", Avalonia.Application.Current.ActualThemeVariant, out object? res) == true
            && res is IBrush brush)
        {
            return brush;
        }

        return PendingBg;
    }

    public string SizeSummaryText
    {
        get
        {
            string orig = FormattingHelper.FormatBytes(OriginalBytes);
            if (OutputBytes is not long outBytes)
            {
                return orig;
            }

            return $"{orig} → {FormattingHelper.FormatBytes(outBytes)}";
        }
    }

    public string SavingsText
    {
        get
        {
            if (Status == QueueItemStatus.FallbackOriginal)
            {
                return "0.0%";
            }

            if (OutputBytes is not long outBytes)
            {
                return string.Empty;
            }

            return FormattingHelper.FormatSavingsPercent(OriginalBytes, outBytes);
        }
    }

    public void MarkStarted()
    {
        Status = QueueItemStatus.Processing;
        ProgressStage = 0;
        ProgressPercent = 0;
        _lastResult = null;
        DecisionSummaryText = string.Empty;
        ErrorMessage = null;
    }

    public void UpdateProgress(uint stage, byte percent)
    {
        ProgressStage = stage;
        ProgressPercent = percent;
        OnPropertyChanged(nameof(StatusBadgeText));
    }

    public void ApplyResult(BatchItemResult result)
    {
        _lastResult = result;
        OutputBytes = result.OutputBytes;
        OutputPath = result.OutputPath;
        ErrorMessage = result.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal
            ? null
            : FormattingHelper.FormatErrorMessage(result.Status, result.ErrorKey, result.ErrorMessage);
        ProgressStage = 4;
        ProgressPercent = 100;

        if (result.Width > 0 && result.Height > 0)
        {
            DimensionsText = $"{result.Width}×{result.Height}";
        }

        ColorFlowText = FormatColorFlow(result);
        DecisionSummaryText = result.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal
            ? FormattingHelper.FormatQueueDecisionTag(
                result.OutputFormat,
                result.SelectedQuality,
                result.SelectedColors,
                result.DecisionFlags,
                result.AchievedSsim2)
            : string.Empty;

        Status = result.Status switch
        {
            NativeStatusCode.Ok => QueueItemStatus.Succeeded,
            NativeStatusCode.FallbackOriginal => QueueItemStatus.FallbackOriginal,
            NativeStatusCode.FallbackLossless => QueueItemStatus.FallbackLossless,
            NativeStatusCode.ErrCancelled => QueueItemStatus.Cancelled,
            _ => QueueItemStatus.Error,
        };
    }

    public void RefreshLocalization()
    {
        OnPropertyChanged(nameof(StatusBadgeText));
        if (_lastResult is BatchItemResult res)
        {
            ColorFlowText = FormatColorFlow(res);
            DecisionSummaryText = res.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal
                ? FormattingHelper.FormatQueueDecisionTag(
                    res.OutputFormat,
                    res.SelectedQuality,
                    res.SelectedColors,
                    res.DecisionFlags,
                    res.AchievedSsim2)
                : string.Empty;
            ErrorMessage = res.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackLossless or NativeStatusCode.FallbackOriginal
                ? null
                : FormattingHelper.FormatErrorMessage(res.Status, res.ErrorKey, res.ErrorMessage);
        }
    }

    public void ApplyHeaderInfo(uint width, uint height, NativeImageFormat format)
    {
        if (width > 0 && height > 0 && DimensionsText == "—")
        {
            DimensionsText = $"{width}×{height}";
        }

        if (format != NativeImageFormat.Auto)
        {
            FormatBadgeText = FormatShortLabel(format);
        }
    }

    public void SetThumbnail(Bitmap? bmp)
    {
        Bitmap? old = Thumbnail;
        Thumbnail = bmp;
        if (!ReferenceEquals(old, bmp))
        {
            old?.Dispose();
        }
    }

    private static string FormatShortLabel(NativeImageFormat fmt) => fmt switch
    {
        NativeImageFormat.Png => "PNG",
        NativeImageFormat.Jpeg => "JPG",
        NativeImageFormat.WebP => "WebP",
        NativeImageFormat.Tiff => "TIFF",
        NativeImageFormat.Bmp => "BMP",
        NativeImageFormat.Gif => "GIF",
        _ => "IMG",
    };

    public void Dispose()
    {
        Bitmap? old = Thumbnail;
        Thumbnail = null;
        old?.Dispose();
    }

    private static string FormatColorFlow(BatchItemResult result)
    {
        if (result.OriginalColorType == NativeColorType.Unknown)
        {
            return string.Empty;
        }

        string src = result.OriginalColorType.ToString();
        string dst = result.OutputColorType == NativeColorType.Indexed && result.PaletteColors > 0
            ? AppStrings.Current.Format("queue.color.indexed", result.PaletteColors)
            : result.OutputColorType.ToString();

        return $"{src} → {dst}";
    }
}
