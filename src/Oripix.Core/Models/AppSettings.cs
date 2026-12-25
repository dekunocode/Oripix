using Oripix.Core.Localization;

namespace Oripix.Core.Models;

public sealed record AppSettings
{
    public PresetKind Preset { get; init; } = PresetKind.SmartAuto;

    // Language & UI Mode
    public AppLanguage Language { get; init; } = AppLanguage.Auto;

    // Smart Auto & UI Mode
    public bool SmartEnabled { get; init; } = true;
    public double TargetSsim2 { get; init; } = 83.0;
    public int TextGuardIndex { get; init; }
    public bool IsAdvancedMode { get; init; }

    // PNG
    public bool LossyEnabled { get; init; } = true;
    public int MaxColors { get; init; } = 256;
    public int DitheringPercent { get; init; } = 100;
    public int OptimizationLevel { get; init; } = 2;
    public bool ZopfliEnabled { get; init; }

    // JPEG / WebP / TIFF
    public int OutputFormatIndex { get; init; }
    public int JpegQuality { get; init; } = 82;
    public bool JpegProgressive { get; init; } = true;
    public int JpegSubsamplingIndex { get; init; }
    public bool WebPLossless { get; init; }
    public int WebPQuality { get; init; } = 82;
    public int WebPMethod { get; init; } = 4;
    public int TiffCompressionIndex { get; init; }

    // Metadata & Output
    public int MetadataPolicyIndex { get; init; }
    public bool KeepOriginalIfLarger { get; init; } = true;
    public bool PreserveTimestamps { get; init; } = true;
    public int OutputModeIndex { get; init; }
    public string OutputSuffix { get; init; } = "_min";
    public string OutputDirectory { get; init; } = string.Empty;
    public bool PreserveFolderStructure { get; init; } = true;
    public bool BackupToRecycleBin { get; init; } = true;
    public int ParallelismDegree { get; init; }
    public bool IsPreviewOpen { get; init; } = true;
    public int PreviewViewModeIndex { get; init; }
    public int PreviewBackdropIndex { get; init; }

    // Window & Layout Persistence
    public double? WindowWidth { get; init; }
    public double? WindowHeight { get; init; }
    public bool WindowMaximized { get; init; }
    public double RightPanelWidth { get; init; } = 340.0;
    public double PreviewSplitRatio { get; init; } = 1.15;

    // Updates
    public bool AutoCheckUpdates { get; init; } = true;
    public long LastUpdateCheckEpoch { get; init; }
}
