using Oripix.Core.Interop;
using Oripix.Core.Localization;

namespace Oripix.Core.Models;

public enum PresetKind
{
    SmartAuto,
    SnsShare,
    BlogWeb,
    UiScreenshot,
    PhotoArchive,
    PrintScan,
    MinSize,
    Custom,
}

public enum SmartQualityTier
{
    NearLossless = 0,
    Recommended = 1,
    Compact = 2,
}

public sealed record CompressionPresetDefinition(
    PresetKind Kind,
    string LocalizationKeyPrefix,
    bool SmartEnabled,
    float TargetSsim2,
    NativeTextGuardMode TextGuard,
    int OutputFormatIndex,
    bool LossyEnabled,
    ushort MaxColors,
    float DitheringLevel,
    byte OptimizationLevel,
    bool ZopfliEnabled,
    NativeMetadataPolicy MetadataPolicy,
    float JpegQuality = 82.0f,
    bool JpegProgressive = true,
    byte JpegChromaSubsampling = 0,
    bool WebPLossless = false,
    float WebPQuality = 82.0f,
    byte WebPMethod = 4,
    byte TiffCompression = 0,
    byte TiffDeflateLevel = 6)
{
    public string DisplayName => AppStrings.Current.Get($"{LocalizationKeyPrefix}.name");
    public string ShortBadge => AppStrings.Current.Get($"{LocalizationKeyPrefix}.badge");
    public string Description => AppStrings.Current.Get($"{LocalizationKeyPrefix}.desc");

    public static CompressionPresetDefinition SmartAuto { get; } = new(
        PresetKind.SmartAuto,
        "preset.smart_auto",
        SmartEnabled: true,
        TargetSsim2: 83.0f,
        TextGuard: NativeTextGuardMode.Auto,
        OutputFormatIndex: 0,
        LossyEnabled: true,
        MaxColors: 256,
        DitheringLevel: 1.0f,
        OptimizationLevel: 2,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.KeepColorProfile,
        JpegQuality: 82.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 0,
        WebPLossless: false,
        WebPQuality: 82.0f,
        WebPMethod: 4,
        TiffCompression: 0,
        TiffDeflateLevel: 6);

    public static CompressionPresetDefinition SnsShare { get; } = new(
        PresetKind.SnsShare,
        "preset.sns_share",
        SmartEnabled: true,
        TargetSsim2: 80.0f,
        TextGuard: NativeTextGuardMode.Auto,
        OutputFormatIndex: 0,
        LossyEnabled: true,
        MaxColors: 256,
        DitheringLevel: 0.9f,
        OptimizationLevel: 2,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.StripAll,
        JpegQuality: 80.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 0,
        WebPLossless: false,
        WebPQuality: 80.0f,
        WebPMethod: 4,
        TiffCompression: 0,
        TiffDeflateLevel: 6);

    public static CompressionPresetDefinition BlogWeb { get; } = new(
        PresetKind.BlogWeb,
        "preset.blog_web",
        SmartEnabled: true,
        TargetSsim2: 76.0f,
        TextGuard: NativeTextGuardMode.Auto,
        OutputFormatIndex: 3,
        LossyEnabled: true,
        MaxColors: 128,
        DitheringLevel: 0.85f,
        OptimizationLevel: 3,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.StripAll,
        JpegQuality: 76.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 0,
        WebPLossless: false,
        WebPQuality: 76.0f,
        WebPMethod: 5,
        TiffCompression: 0,
        TiffDeflateLevel: 9);

    public static CompressionPresetDefinition UiScreenshot { get; } = new(
        PresetKind.UiScreenshot,
        "preset.ui_screenshot",
        SmartEnabled: true,
        TargetSsim2: 88.0f,
        TextGuard: NativeTextGuardMode.ForceOn,
        OutputFormatIndex: 0,
        LossyEnabled: true,
        MaxColors: 256,
        DitheringLevel: 1.0f,
        OptimizationLevel: 3,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.KeepColorProfile,
        JpegQuality: 90.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 2,
        WebPLossless: false,
        WebPQuality: 88.0f,
        WebPMethod: 5,
        TiffCompression: 0,
        TiffDeflateLevel: 6);

    public static CompressionPresetDefinition PhotoArchive { get; } = new(
        PresetKind.PhotoArchive,
        "preset.photo_archive",
        SmartEnabled: true,
        TargetSsim2: 89.0f,
        TextGuard: NativeTextGuardMode.Auto,
        OutputFormatIndex: 0,
        LossyEnabled: true,
        MaxColors: 256,
        DitheringLevel: 1.0f,
        OptimizationLevel: 3,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.KeepAllSafe,
        JpegQuality: 90.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 1,
        WebPLossless: false,
        WebPQuality: 90.0f,
        WebPMethod: 5,
        TiffCompression: 0,
        TiffDeflateLevel: 6);

    public static CompressionPresetDefinition PrintScan { get; } = new(
        PresetKind.PrintScan,
        "preset.print_scan",
        SmartEnabled: false,
        TargetSsim2: 100.0f,
        TextGuard: NativeTextGuardMode.Off,
        OutputFormatIndex: 0,
        LossyEnabled: false,
        MaxColors: 256,
        DitheringLevel: 1.0f,
        OptimizationLevel: 3,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.KeepAllSafe,
        JpegQuality: 94.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 2,
        WebPLossless: true,
        WebPQuality: 95.0f,
        WebPMethod: 5,
        TiffCompression: 0,
        TiffDeflateLevel: 6);

    public static CompressionPresetDefinition MinSize { get; } = new(
        PresetKind.MinSize,
        "preset.min_size",
        SmartEnabled: true,
        TargetSsim2: 74.0f,
        TextGuard: NativeTextGuardMode.Off,
        OutputFormatIndex: 5,
        LossyEnabled: true,
        MaxColors: 128,
        DitheringLevel: 0.85f,
        OptimizationLevel: 4,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.StripAll,
        JpegQuality: 74.0f,
        JpegProgressive: true,
        JpegChromaSubsampling: 0,
        WebPLossless: false,
        WebPQuality: 74.0f,
        WebPMethod: 6,
        TiffCompression: 0,
        TiffDeflateLevel: 9);

    public static CompressionPresetDefinition Custom { get; } = new(
        PresetKind.Custom,
        "preset.custom",
        SmartEnabled: true,
        TargetSsim2: 83.0f,
        TextGuard: NativeTextGuardMode.Auto,
        OutputFormatIndex: 0,
        LossyEnabled: true,
        MaxColors: 256,
        DitheringLevel: 1.0f,
        OptimizationLevel: 2,
        ZopfliEnabled: false,
        MetadataPolicy: NativeMetadataPolicy.KeepColorProfile);

    public static IReadOnlyList<CompressionPresetDefinition> Selectable { get; } =
    [
        SmartAuto,
        SnsShare,
        BlogWeb,
        UiScreenshot,
        PhotoArchive,
        PrintScan,
        MinSize,
    ];

    public static IReadOnlyList<CompressionPresetDefinition> All { get; } =
    [
        SmartAuto,
        SnsShare,
        BlogWeb,
        UiScreenshot,
        PhotoArchive,
        PrintScan,
        MinSize,
        Custom,
    ];

    public static CompressionPresetDefinition FromKind(PresetKind kind) => kind switch
    {
        PresetKind.SmartAuto => SmartAuto,
        PresetKind.SnsShare => SnsShare,
        PresetKind.BlogWeb => BlogWeb,
        PresetKind.UiScreenshot => UiScreenshot,
        PresetKind.PhotoArchive => PhotoArchive,
        PresetKind.PrintScan => PrintScan,
        PresetKind.MinSize => MinSize,
        PresetKind.Custom => Custom,
        _ => SmartAuto,
    };
}
