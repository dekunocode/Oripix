using System.Runtime.InteropServices;

namespace Oripix.Core.Interop;

public enum NativeStatusCode : int
{
    Ok = 0,
    FallbackOriginal = 1,
    FallbackLossless = 2,
    ErrInvalidArg = -1,
    ErrUnsupportedFormat = -2,
    ErrDecodeFailed = -3,
    ErrEncodeFailed = -4,
    ErrCancelled = -5,
    ErrAbiMismatch = -6,
    ErrInternalPanic = -99,
}

public enum NativeImageFormat : uint
{
    Auto = 0,
    Png = 1,
    Jpeg = 2,
    WebP = 3,
    Tiff = 4,
    Bmp = 5,
    Gif = 6,
}

public enum NativeMetadataPolicy : uint
{
    StripAll = 0,
    KeepColorProfile = 1,
    KeepAllSafe = 2,
}

public enum NativeColorType : uint
{
    Unknown = 0,
    Grayscale = 1,
    Rgb = 2,
    Indexed = 3,
    GrayscaleAlpha = 4,
    Rgba = 5,
    Cmyk = 6,
}

public enum NativeSmartMode : byte
{
    Off = 0,
    FastPreview = 1,
    Accurate = 2,
}

public enum NativeTextGuardMode : byte
{
    Auto = 0,
    ForceOn = 1,
    Off = 2,
}

[Flags]
public enum NativeDecisionFlags : uint
{
    None = 0,
    SmartUsed = 1u << 0,
    PngFallbackLosslessQuality = 1u << 1,
    PngLowColorsLossless = 1u << 2,
    WebPChoseLossless = 1u << 3,
    TextGuardApplied = 1u << 4,
    FastPreviewEstimate = 1u << 5,
    MetricComputed = 1u << 6,
    FormatAutoSelected = 1u << 7,
}

[StructLayout(LayoutKind.Sequential)]
public struct PngOptionsNative
{
    public byte LossyEnabled;
    public byte OptimizationLevel;
    public byte ZopfliEnabled;
    public byte Pad0;
    public ushort MaxColors;
    public ushort Pad1;
    public float DitheringLevel;
}

[StructLayout(LayoutKind.Sequential)]
public struct JpegOptionsNative
{
    public float Quality;
    public byte Progressive;
    public byte ChromaSubsampling;
    public byte OptimizeCoding;
    public byte Pad;
}

[StructLayout(LayoutKind.Sequential)]
public struct WebPOptionsNative
{
    public byte Lossless;
    public byte Method;
    public byte Pad0;
    public byte Pad1;
    public float Quality;
}

[StructLayout(LayoutKind.Sequential)]
public struct TiffOptionsNative
{
    public byte Compression;
    public byte DeflateLevel;
    public byte Pad0;
    public byte Pad1;
}

[StructLayout(LayoutKind.Sequential)]
public struct AllFormatOptionsNative
{
    public PngOptionsNative Png;
    public JpegOptionsNative Jpeg;
    public WebPOptionsNative WebP;
    public TiffOptionsNative Tiff;
}

[StructLayout(LayoutKind.Sequential)]
public struct SmartOptionsNative
{
    public byte Mode;
    public byte ComputeMetric;
    public byte TextGuard;
    public byte FormatAutoSelect;
    public float TargetSsim2;
    public float MinQuality;
    public float MaxQuality;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct CompressRequestNative
{
    public uint StructSize;
    public uint AbiVersion;
    public uint InputFormat;
    public uint OutputFormat;
    public uint MetadataPolicy;
    public byte FallbackIfLarger;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public AllFormatOptionsNative Options;
    public SmartOptionsNative Smart;
    public byte* CancelFlag;
    public delegate* unmanaged[Cdecl]<uint, byte, void*, byte> ProgressCallback;
    public void* UserData;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct CompressResultNative
{
    public int Status;
    public uint DetectedFormat;
    public byte* OutputPtr;
    public nuint OutputLen;
    public nuint OutputCap;
    public byte* ErrorMsgPtr;
    public nuint ErrorMsgLen;
    public nuint ErrorMsgCap;
    public uint Width;
    public uint Height;
    public uint OriginalColorType;
    public uint OutputColorType;
    public ushort PaletteColors;
    public ushort SelectedColors;
    public float AchievedSsim2;
    public float SelectedQuality;
    public uint DecisionFlags;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct DecodedImageResultNative
{
    public int Status;
    public uint DetectedFormat;
    public uint Width;
    public uint Height;
    public byte* RgbaPtr;
    public nuint RgbaLen;
    public nuint RgbaCap;
    public byte* ErrorMsgPtr;
    public nuint ErrorMsgLen;
    public nuint ErrorMsgCap;
}
