using System.IO.Compression;
using Oripix.Core.Interop;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class NativeEngineTests
{
    [Fact]
    public void AbiVersion_And_Capabilities_MatchExpected()
    {
        uint abi = OripixNativeEngine.GetAbiVersion();
        uint caps = OripixNativeEngine.GetCapabilities();

        Assert.Equal(OripixNativeEngine.ExpectedAbiVersion, abi);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapPng);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapJpeg);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapWebP);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapTiff);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapBmp);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapGif);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapSmartAuto);
        Assert.NotEqual(0u, caps & OripixNativeEngine.CapWebPMetadata);
    }

    [Fact]
    public void StructSizes_MatchRustNativeLayout()
    {
        var (nativeReq, nativeRes) = OripixNativeEngine.GetNativeStructSizes();
        var (managedReq, managedRes) = OripixNativeEngine.GetManagedStructSizes();
        nuint nativeDecoded = OripixNativeEngine.GetNativeDecodedStructSize();
        int managedDecoded = OripixNativeEngine.GetManagedDecodedStructSize();

        Assert.Equal((nuint)managedReq, nativeReq);
        Assert.Equal((nuint)managedRes, nativeRes);
        Assert.Equal((nuint)managedDecoded, nativeDecoded);
    }

    [Fact]
    public void Compress_LossyPng_ReducesSizeAndPopulatesMetadata()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(128, 128);

        var result = OripixNativeEngine.Compress(
            input,
            new CompressionOptions
            {
                LossyEnabled = true,
                OptimizationLevel = 2,
                MaxColors = 128,
                DitheringLevel = 1.0f,
                FallbackIfLarger = true,
            });

        Assert.Equal(NativeStatusCode.Ok, result.Status);
        Assert.Equal(NativeImageFormat.Png, result.DetectedFormat);
        Assert.NotNull(result.Data);
        Assert.True(result.Data.Length < input.Length);
        Assert.Equal([0x89, 0x50, 0x4E, 0x47], result.Data[..4]);
        Assert.Equal(128u, result.Width);
        Assert.Equal(128u, result.Height);
        Assert.Equal(NativeColorType.Rgba, result.OriginalColorType);
        Assert.Equal(NativeColorType.Indexed, result.OutputColorType);
        Assert.InRange(result.PaletteColors, (ushort)1, (ushort)128);
        Assert.Null(result.ErrorMessage);
    }

    [Fact]
    public void Compress_LosslessPng_ReducesSize()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(96, 96, CompressionLevel.NoCompression);

        var result = OripixNativeEngine.Compress(
            input,
            new CompressionOptions
            {
                LossyEnabled = false,
                OptimizationLevel = 2,
                FallbackIfLarger = true,
            });

        Assert.Equal(NativeStatusCode.Ok, result.Status);
        Assert.NotNull(result.Data);
        Assert.True(result.Data.Length < input.Length);
        Assert.Equal(NativeColorType.Rgba, result.OutputColorType);
    }

    [Fact]
    public void Compress_ZopfliPng_Succeeds()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(64, 64);

        var result = OripixNativeEngine.Compress(
            input,
            new CompressionOptions
            {
                LossyEnabled = true,
                OptimizationLevel = 1,
                ZopfliEnabled = true,
                MaxColors = 128,
                FallbackIfLarger = true,
            });

        Assert.Equal(NativeStatusCode.Ok, result.Status);
        Assert.NotNull(result.Data);
        Assert.True(result.Data.Length < input.Length);
    }

    [Fact]
    public void Compress_FallbackIfLarger_ReturnsFallbackOriginalOnAlreadyOptimalPng()
    {
        byte[] optimal = TestPngBuilder.CreateSolidTinyPng();

        var result = OripixNativeEngine.Compress(
            optimal,
            new CompressionOptions
            {
                LossyEnabled = false,
                OptimizationLevel = 6,
                FallbackIfLarger = true,
            });

        Assert.Equal(NativeStatusCode.FallbackOriginal, result.Status);
        Assert.Null(result.Data);
        Assert.Equal(1u, result.Width);
        Assert.Equal(1u, result.Height);
    }

    [Fact]
    public void Compress_InvalidBytes_ReturnsUnsupportedFormatWithErrorMessage()
    {
        var result = OripixNativeEngine.Compress(
            "not-a-png"u8,
            new CompressionOptions { FallbackIfLarger = true });

        Assert.Equal(NativeStatusCode.ErrUnsupportedFormat, result.Status);
        Assert.Null(result.Data);
        Assert.False(string.IsNullOrWhiteSpace(result.ErrorMessage));
    }

    [Fact]
    public void Compress_PreCancelledToken_ReturnsErrCancelled()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(32, 32);
        using var cts = new CancellationTokenSource();
        cts.Cancel();

        var result = OripixNativeEngine.Compress(
            input,
            new CompressionOptions { FallbackIfLarger = true },
            cancellationToken: cts.Token);

        Assert.Equal(NativeStatusCode.ErrCancelled, result.Status);
        Assert.Null(result.Data);
    }

    [Fact]
    public void Compress_ProgressCallback_ReceivesIncreasingStages()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(64, 64);
        var reported = new List<CompressionProgress>();
        var progress = new SyncProgress(reported.Add);

        var result = OripixNativeEngine.Compress(
            input,
            new CompressionOptions { LossyEnabled = true, FallbackIfLarger = true },
            progress: progress);

        Assert.Equal(NativeStatusCode.Ok, result.Status);
        Assert.True(reported.Count >= 4);
        Assert.Equal((0u, (byte)0), (reported[0].Stage, reported[0].Percent));
        Assert.Equal((byte)100, reported[^1].Percent);
    }

    [Fact]
    public void Compress_CrossFormat_PngToJpegWebPTiff_AndDecodeRgbaTiff()
    {
        byte[] png = TestPngBuilder.CreateRgbaTexturedPng(96, 96);

        var jpegRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.Jpeg,
                JpegQuality = 85f,
                JpegProgressive = true,
            });
        Assert.Equal(NativeStatusCode.Ok, jpegRes.Status);
        Assert.Equal(NativeImageFormat.Jpeg, jpegRes.DetectedFormat);
        Assert.NotNull(jpegRes.Data);
        Assert.Equal([0xFF, 0xD8, 0xFF], jpegRes.Data[..3]);

        var webpRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.WebP,
                WebPLossless = false,
                WebPQuality = 80f,
                WebPMethod = 4,
            });
        Assert.Equal(NativeStatusCode.Ok, webpRes.Status);
        Assert.Equal(NativeImageFormat.WebP, webpRes.DetectedFormat);
        Assert.NotNull(webpRes.Data);
        Assert.Equal("RIFF"u8.ToArray(), webpRes.Data[..4]);
        Assert.Equal("WEBP"u8.ToArray(), webpRes.Data[8..12]);

        var tiffRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.Tiff,
                TiffCompression = 0, // Deflate
                TiffDeflateLevel = 6,
            });
        Assert.Equal(NativeStatusCode.Ok, tiffRes.Status);
        Assert.Equal(NativeImageFormat.Tiff, tiffRes.DetectedFormat);
        Assert.NotNull(tiffRes.Data);

        // Recompress TIFF with LZW
        var tiffLzw = OripixNativeEngine.Compress(
            tiffRes.Data,
            new CompressionOptions
            {
                TiffCompression = 1, // Lzw
                FallbackIfLarger = false,
            });
        Assert.Equal(NativeStatusCode.Ok, tiffLzw.Status);
        Assert.Equal(NativeImageFormat.Tiff, tiffLzw.DetectedFormat);
        Assert.NotNull(tiffLzw.Data);

        // Decode TIFF to RGBA for universal UI preview
        var decoded = OripixNativeEngine.DecodeRgba(tiffLzw.Data);
        Assert.Equal(NativeStatusCode.Ok, decoded.Status);
        Assert.Equal(NativeImageFormat.Tiff, decoded.DetectedFormat);
        Assert.Equal(96u, decoded.Width);
        Assert.Equal(96u, decoded.Height);
        Assert.NotNull(decoded.RgbaPixels);
        Assert.Equal(96 * 96 * 4, decoded.RgbaPixels.Length);
    }

    [Fact]
    public void Compress_SmartAuto_JpegWebPPng_ReturnsMetricsAndDecisions()
    {
        byte[] photoPng = TestPngBuilder.CreatePhotoLikePng(128, 128);

        // Create high-quality JPEG & WebP inputs via cross-format conversion
        var highJpeg = OripixNativeEngine.Compress(
            photoPng,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.Jpeg,
                JpegQuality = 98f,
                JpegProgressive = false,
                JpegChromaSubsampling = 2,
            });
        Assert.Equal(NativeStatusCode.Ok, highJpeg.Status);
        Assert.NotNull(highJpeg.Data);

        var smartJpeg = OripixNativeEngine.Compress(
            highJpeg.Data,
            new CompressionOptions
            {
                SmartMode = NativeSmartMode.Accurate,
                TargetSsim2 = 82f,
                FallbackIfLarger = true,
            });
        Assert.Equal(NativeStatusCode.Ok, smartJpeg.Status);
        Assert.NotNull(smartJpeg.Data);
        Assert.True(smartJpeg.Data.Length < highJpeg.Data.Length);
        Assert.NotNull(smartJpeg.AchievedSsim2);
        Assert.True(
            smartJpeg.AchievedSsim2 >= 80f,
            $"AchievedSsim2={smartJpeg.AchievedSsim2}, SelectedQuality={smartJpeg.SelectedQuality}, Flags={smartJpeg.DecisionFlags}");
        Assert.NotNull(smartJpeg.SelectedQuality);
        Assert.True(smartJpeg.DecisionFlags.HasFlag(NativeDecisionFlags.SmartUsed));
        Assert.True(smartJpeg.DecisionFlags.HasFlag(NativeDecisionFlags.MetricComputed));

        var highWebP = OripixNativeEngine.Compress(
            photoPng,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.WebP,
                WebPLossless = true,
                WebPMethod = 2,
            });
        Assert.Equal(NativeStatusCode.Ok, highWebP.Status);
        Assert.NotNull(highWebP.Data);

        var smartWebP = OripixNativeEngine.Compress(
            highWebP.Data,
            new CompressionOptions
            {
                SmartMode = NativeSmartMode.FastPreview,
                TargetSsim2 = 80f,
                FallbackIfLarger = true,
            });
        Assert.Equal(NativeStatusCode.Ok, smartWebP.Status);
        Assert.NotNull(smartWebP.Data);
        Assert.NotNull(smartWebP.AchievedSsim2);
        Assert.True(smartWebP.DecisionFlags.HasFlag(NativeDecisionFlags.FastPreviewEstimate));

        var smartPng = OripixNativeEngine.Compress(
            photoPng,
            new CompressionOptions
            {
                SmartMode = NativeSmartMode.Accurate,
                TargetSsim2 = 75f,
                FallbackIfLarger = true,
            });
        Assert.True(smartPng.Status is NativeStatusCode.Ok or NativeStatusCode.FallbackOriginal);
        Assert.NotNull(smartPng.AchievedSsim2);
        Assert.True(smartPng.DecisionFlags.HasFlag(NativeDecisionFlags.SmartUsed));
    }

    [Fact]
    public void Compress_ManualMode_WithComputeMetric_PopulatesAchievedSsim2()
    {
        byte[] png = TestPngBuilder.CreateRgbaTexturedPng(64, 64);

        var lossyRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions
            {
                LossyEnabled = true,
                MaxColors = 64,
                ComputeMetric = true,
                FallbackIfLarger = true,
            });
        Assert.Equal(NativeStatusCode.Ok, lossyRes.Status);
        Assert.NotNull(lossyRes.AchievedSsim2);
        Assert.True(lossyRes.DecisionFlags.HasFlag(NativeDecisionFlags.MetricComputed));
        Assert.False(lossyRes.DecisionFlags.HasFlag(NativeDecisionFlags.SmartUsed));

        var losslessRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions
            {
                LossyEnabled = false,
                ComputeMetric = true,
                FallbackIfLarger = false,
            });
        Assert.Equal(NativeStatusCode.Ok, losslessRes.Status);
        Assert.Equal(100f, losslessRes.AchievedSsim2);
    }

    [Fact]
    public void Compress_FormatAutoSelect_PicksSmallestAndPreservesAlpha()
    {
        byte[] photoPng = TestPngBuilder.CreatePhotoLikePng(96, 96);
        var opaqueAuto = OripixNativeEngine.Compress(
            photoPng,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.Auto,
                SmartMode = NativeSmartMode.Accurate,
                FormatAutoSelect = true,
                TargetSsim2 = 78f,
                FallbackIfLarger = true,
            });
        Assert.Equal(NativeStatusCode.Ok, opaqueAuto.Status);
        Assert.True(opaqueAuto.DecisionFlags.HasFlag(NativeDecisionFlags.FormatAutoSelected));
        Assert.True(opaqueAuto.DetectedFormat is NativeImageFormat.WebP or NativeImageFormat.Jpeg);
        Assert.NotNull(opaqueAuto.Data);
        Assert.True(opaqueAuto.Data.Length < photoPng.Length);

        byte[] alphaPng = TestPngBuilder.CreateRgbaTexturedPng(96, 96);
        var alphaAuto = OripixNativeEngine.Compress(
            alphaPng,
            new CompressionOptions
            {
                OutputFormat = NativeImageFormat.Auto,
                SmartMode = NativeSmartMode.Accurate,
                FormatAutoSelect = true,
                TargetSsim2 = 80f,
                FallbackIfLarger = false,
            });
        Assert.Equal(NativeStatusCode.Ok, alphaAuto.Status);
        Assert.True(alphaAuto.DecisionFlags.HasFlag(NativeDecisionFlags.FormatAutoSelected));
        Assert.NotEqual(NativeImageFormat.Jpeg, alphaAuto.DetectedFormat);
    }

    private sealed class SyncProgress(Action<CompressionProgress> handler) : IProgress<CompressionProgress>
    {
        public void Report(CompressionProgress value) => handler(value);
    }
}
