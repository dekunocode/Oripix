using System.Buffers.Binary;
using Oripix.Core.Interop;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class ImageHeaderReaderTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-hdr-" + Guid.NewGuid().ToString("N")[..8]);

    public ImageHeaderReaderTests()
    {
        Directory.CreateDirectory(_tempDir);
    }

    public void Dispose()
    {
        if (Directory.Exists(_tempDir))
        {
            Directory.Delete(_tempDir, recursive: true);
        }
    }

    [Fact]
    public void TryRead_ReadsDimensionsAndFormatForPngJpegWebPTiff()
    {
        byte[] png = TestPngBuilder.CreatePhotoLikePng(123, 77);
        Assert.True(ImageHeaderReader.TryRead(png, out var pngInfo));
        Assert.Equal((123u, 77u, NativeImageFormat.Png), (pngInfo.Width, pngInfo.Height, pngInfo.Format));

        var jpgRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions { OutputFormat = NativeImageFormat.Jpeg, JpegQuality = 85f });
        Assert.Equal(NativeStatusCode.Ok, jpgRes.Status);
        Assert.True(ImageHeaderReader.TryRead(jpgRes.Data, out var jpgInfo));
        Assert.Equal((123u, 77u, NativeImageFormat.Jpeg), (jpgInfo.Width, jpgInfo.Height, jpgInfo.Format));

        var webpLossy = OripixNativeEngine.Compress(
            png,
            new CompressionOptions { OutputFormat = NativeImageFormat.WebP, WebPLossless = false, WebPQuality = 80f });
        Assert.Equal(NativeStatusCode.Ok, webpLossy.Status);
        Assert.True(ImageHeaderReader.TryRead(webpLossy.Data, out var webpInfo1));
        Assert.Equal((123u, 77u, NativeImageFormat.WebP), (webpInfo1.Width, webpInfo1.Height, webpInfo1.Format));

        var webpLossless = OripixNativeEngine.Compress(
            png,
            new CompressionOptions { OutputFormat = NativeImageFormat.WebP, WebPLossless = true });
        Assert.Equal(NativeStatusCode.Ok, webpLossless.Status);
        Assert.True(ImageHeaderReader.TryRead(webpLossless.Data, out var webpInfo2));
        Assert.Equal((123u, 77u, NativeImageFormat.WebP), (webpInfo2.Width, webpInfo2.Height, webpInfo2.Format));

        var tiffRes = OripixNativeEngine.Compress(
            png,
            new CompressionOptions { OutputFormat = NativeImageFormat.Tiff });
        Assert.Equal(NativeStatusCode.Ok, tiffRes.Status);
        Assert.True(ImageHeaderReader.TryRead(tiffRes.Data, out var tiffInfo));
        Assert.Equal((123u, 77u, NativeImageFormat.Tiff), (tiffInfo.Width, tiffInfo.Height, tiffInfo.Format));

        string path = Path.Combine(_tempDir, "sample.webp");
        File.WriteAllBytes(path, webpLossy.Data!);
        Assert.True(ImageHeaderReader.TryRead(path, out var fileInfo));
        Assert.Equal(webpInfo1, fileInfo);
    }

    [Fact]
    public void TryRead_ReadsDimensionsForGifAndBmp()
    {
        byte[] gif = new byte[10];
        "GIF89a"u8.CopyTo(gif);
        BinaryPrimitives.WriteUInt16LittleEndian(gif.AsSpan(6, 2), 320);
        BinaryPrimitives.WriteUInt16LittleEndian(gif.AsSpan(8, 2), 240);
        Assert.True(ImageHeaderReader.TryRead(gif, out var gifInfo));
        Assert.Equal((320u, 240u, NativeImageFormat.Gif), (gifInfo.Width, gifInfo.Height, gifInfo.Format));

        byte[] bmp = new byte[26];
        bmp[0] = (byte)'B';
        bmp[1] = (byte)'M';
        BinaryPrimitives.WriteUInt32LittleEndian(bmp.AsSpan(14, 4), 40);
        BinaryPrimitives.WriteInt32LittleEndian(bmp.AsSpan(18, 4), 640);
        BinaryPrimitives.WriteInt32LittleEndian(bmp.AsSpan(22, 4), -480); // Top-down negative height
        Assert.True(ImageHeaderReader.TryRead(bmp, out var bmpInfo));
        Assert.Equal((640u, 480u, NativeImageFormat.Bmp), (bmpInfo.Width, bmpInfo.Height, bmpInfo.Format));
    }
}
