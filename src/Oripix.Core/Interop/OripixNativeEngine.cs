using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace Oripix.Core.Interop;

public sealed record CompressionOptions
{
    public NativeImageFormat InputFormat { get; init; } = NativeImageFormat.Auto;
    public NativeImageFormat OutputFormat { get; init; } = NativeImageFormat.Auto;
    public NativeMetadataPolicy MetadataPolicy { get; init; } = NativeMetadataPolicy.KeepColorProfile;
    public bool FallbackIfLarger { get; init; } = true;

    // PNG
    public bool LossyEnabled { get; init; } = true;
    public byte OptimizationLevel { get; init; } = 2;
    public bool ZopfliEnabled { get; init; }
    public ushort MaxColors { get; init; } = 256;
    public float DitheringLevel { get; init; } = 1.0f;

    // JPEG
    public float JpegQuality { get; init; } = 82.0f;
    public bool JpegProgressive { get; init; } = true;
    public byte JpegChromaSubsampling { get; init; }
    public bool JpegOptimizeCoding { get; init; } = true;

    // WebP
    public bool WebPLossless { get; init; }
    public float WebPQuality { get; init; } = 82.0f;
    public byte WebPMethod { get; init; } = 4;

    // TIFF
    public byte TiffCompression { get; init; }
    public byte TiffDeflateLevel { get; init; } = 6;

    // Smart Auto / Perceptual Metric
    public NativeSmartMode SmartMode { get; init; } = NativeSmartMode.Off;
    public bool ComputeMetric { get; init; }
    public NativeTextGuardMode TextGuard { get; init; } = NativeTextGuardMode.Auto;
    public bool FormatAutoSelect { get; init; }
    public float TargetSsim2 { get; init; } = 83.0f;
    public float MinQuality { get; init; }
    public float MaxQuality { get; init; }
}

public readonly record struct CompressionProgress(uint Stage, byte Percent);

public sealed record CompressionOutput
{
    public required NativeStatusCode Status { get; init; }
    public NativeImageFormat DetectedFormat { get; init; }
    public byte[]? Data { get; init; }
    public string? ErrorMessage { get; init; }
    public uint Width { get; init; }
    public uint Height { get; init; }
    public NativeColorType OriginalColorType { get; init; }
    public NativeColorType OutputColorType { get; init; }
    public ushort PaletteColors { get; init; }
    public float? AchievedSsim2 { get; init; }
    public float? SelectedQuality { get; init; }
    public ushort SelectedColors { get; init; }
    public NativeDecisionFlags DecisionFlags { get; init; }
}

public sealed record DecodedRgbaImage
{
    public required NativeStatusCode Status { get; init; }
    public NativeImageFormat DetectedFormat { get; init; }
    public uint Width { get; init; }
    public uint Height { get; init; }
    public byte[]? RgbaPixels { get; init; }
    public string? ErrorMessage { get; init; }
}

public static class OripixNativeEngine
{
    public const uint ExpectedAbiVersion = 3;

    public const uint CapPng = 1u << 0;
    public const uint CapJpeg = 1u << 1;
    public const uint CapWebP = 1u << 2;
    public const uint CapTiff = 1u << 3;
    public const uint CapBmp = 1u << 4;
    public const uint CapGif = 1u << 5;
    public const uint CapSmartAuto = 1u << 6;
    public const uint CapWebPMetadata = 1u << 7;

    public static uint GetAbiVersion() => NativeMethods.AbiVersion();

    public static uint GetCapabilities() => NativeMethods.Capabilities();

    public static unsafe (nuint RequestSize, nuint ResultSize) GetNativeStructSizes()
    {
        nuint req = 0;
        nuint res = 0;
        NativeMethods.StructSizes(&req, &res);
        return (req, res);
    }

    public static unsafe (int RequestSize, int ResultSize) GetManagedStructSizes()
    {
        return (sizeof(CompressRequestNative), sizeof(CompressResultNative));
    }

    public static nuint GetNativeDecodedStructSize() => NativeMethods.DecodedStructSize();

    public static unsafe int GetManagedDecodedStructSize() => sizeof(DecodedImageResultNative);

    public static unsafe CompressionOutput Compress(
        ReadOnlySpan<byte> input,
        CompressionOptions? options = null,
        IProgress<CompressionProgress>? progress = null,
        CancellationToken cancellationToken = default)
    {
        options ??= new CompressionOptions();

        var cancelFlag = new byte[1];
        if (cancellationToken.IsCancellationRequested)
        {
            cancelFlag[0] = 1;
        }

        using var reg = cancellationToken.Register(
            static state =>
            {
                var arr = (byte[])state!;
                Volatile.Write(ref arr[0], 1);
            },
            cancelFlag);

        ProgressState? progressState = progress is null && !cancellationToken.CanBeCanceled
            ? null
            : new ProgressState(progress, cancellationToken);

        var progressHandle = progressState is null
            ? default
            : GCHandle.Alloc(progressState);

        var result = new CompressResultNative();

        try
        {
            fixed (byte* inputPtr = input)
            fixed (byte* cancelPtr = cancelFlag)
            {
                var request = new CompressRequestNative
                {
                    StructSize = (uint)sizeof(CompressRequestNative),
                    AbiVersion = ExpectedAbiVersion,
                    InputFormat = (uint)options.InputFormat,
                    OutputFormat = (uint)options.OutputFormat,
                    MetadataPolicy = (uint)options.MetadataPolicy,
                    FallbackIfLarger = options.FallbackIfLarger ? (byte)1 : (byte)0,
                    Options = new AllFormatOptionsNative
                    {
                        Png = new PngOptionsNative
                        {
                            LossyEnabled = options.LossyEnabled ? (byte)1 : (byte)0,
                            OptimizationLevel = options.OptimizationLevel,
                            ZopfliEnabled = options.ZopfliEnabled ? (byte)1 : (byte)0,
                            MaxColors = options.MaxColors,
                            DitheringLevel = options.DitheringLevel,
                        },
                        Jpeg = new JpegOptionsNative
                        {
                            Quality = options.JpegQuality,
                            Progressive = options.JpegProgressive ? (byte)1 : (byte)0,
                            ChromaSubsampling = options.JpegChromaSubsampling,
                            OptimizeCoding = options.JpegOptimizeCoding ? (byte)1 : (byte)0,
                        },
                        WebP = new WebPOptionsNative
                        {
                            Lossless = options.WebPLossless ? (byte)1 : (byte)0,
                            Method = options.WebPMethod,
                            Quality = options.WebPQuality,
                        },
                        Tiff = new TiffOptionsNative
                        {
                            Compression = options.TiffCompression,
                            DeflateLevel = options.TiffDeflateLevel,
                        },
                    },
                    Smart = new SmartOptionsNative
                    {
                        Mode = (byte)options.SmartMode,
                        ComputeMetric = options.ComputeMetric ? (byte)1 : (byte)0,
                        TextGuard = (byte)options.TextGuard,
                        FormatAutoSelect = options.FormatAutoSelect ? (byte)1 : (byte)0,
                        TargetSsim2 = options.TargetSsim2,
                        MinQuality = options.MinQuality,
                        MaxQuality = options.MaxQuality,
                    },
                    CancelFlag = cancelPtr,
                    ProgressCallback = progressHandle.IsAllocated ? &OnNativeProgress : null,
                    UserData = progressHandle.IsAllocated ? (void*)GCHandle.ToIntPtr(progressHandle) : null,
                };

                byte dummy = 0;
                byte* safeInputPtr = input.IsEmpty ? &dummy : inputPtr;

                NativeMethods.Compress(safeInputPtr, (nuint)input.Length, &request, &result);
            }

            byte[]? outputData = null;
            if (result.OutputPtr is not null && result.OutputLen > 0)
            {
                int len = checked((int)result.OutputLen);
                outputData = new byte[len];
                new ReadOnlySpan<byte>(result.OutputPtr, len).CopyTo(outputData);
            }

            string? errorMsg = null;
            if (result.ErrorMsgPtr is not null && result.ErrorMsgLen > 0)
            {
                int msgLen = checked((int)result.ErrorMsgLen);
                errorMsg = Encoding.UTF8.GetString(result.ErrorMsgPtr, msgLen);
            }

            var flags = (NativeDecisionFlags)result.DecisionFlags;
            return new CompressionOutput
            {
                Status = (NativeStatusCode)result.Status,
                DetectedFormat = (NativeImageFormat)result.DetectedFormat,
                Data = outputData,
                ErrorMessage = errorMsg,
                Width = result.Width,
                Height = result.Height,
                OriginalColorType = (NativeColorType)result.OriginalColorType,
                OutputColorType = (NativeColorType)result.OutputColorType,
                PaletteColors = result.PaletteColors,
                AchievedSsim2 = flags.HasFlag(NativeDecisionFlags.MetricComputed) ? result.AchievedSsim2 : null,
                SelectedQuality = result.SelectedQuality > 0.0f ? result.SelectedQuality : null,
                SelectedColors = result.SelectedColors,
                DecisionFlags = flags,
            };
        }
        finally
        {
            NativeMethods.FreeResult(&result);
            if (progressHandle.IsAllocated)
            {
                progressHandle.Free();
            }
        }
    }

    public static unsafe DecodedRgbaImage DecodeRgba(ReadOnlySpan<byte> input)
    {
        var result = new DecodedImageResultNative();
        try
        {
            fixed (byte* inputPtr = input)
            {
                byte dummy = 0;
                byte* safePtr = input.IsEmpty ? &dummy : inputPtr;
                NativeMethods.DecodeRgba(safePtr, (nuint)input.Length, &result);
            }

            byte[]? rgba = null;
            if (result.RgbaPtr is not null && result.RgbaLen > 0)
            {
                int len = checked((int)result.RgbaLen);
                rgba = new byte[len];
                new ReadOnlySpan<byte>(result.RgbaPtr, len).CopyTo(rgba);
            }

            string? errorMsg = null;
            if (result.ErrorMsgPtr is not null && result.ErrorMsgLen > 0)
            {
                int msgLen = checked((int)result.ErrorMsgLen);
                errorMsg = Encoding.UTF8.GetString(result.ErrorMsgPtr, msgLen);
            }

            return new DecodedRgbaImage
            {
                Status = (NativeStatusCode)result.Status,
                DetectedFormat = (NativeImageFormat)result.DetectedFormat,
                Width = result.Width,
                Height = result.Height,
                RgbaPixels = rgba,
                ErrorMessage = errorMsg,
            };
        }
        finally
        {
            NativeMethods.FreeDecoded(&result);
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static unsafe byte OnNativeProgress(uint stage, byte percent, void* userData)
    {
        if (userData is null)
        {
            return 0;
        }

        var handle = GCHandle.FromIntPtr((nint)userData);
        if (handle.Target is not ProgressState state)
        {
            return 0;
        }

        state.Progress?.Report(new CompressionProgress(stage, percent));
        return state.CancellationToken.IsCancellationRequested ? (byte)1 : (byte)0;
    }

    private sealed record ProgressState(
        IProgress<CompressionProgress>? Progress,
        CancellationToken CancellationToken);
}
