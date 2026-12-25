using System.Buffers.Binary;
using System.IO.Compression;
using Avalonia;
using Oripix.Core.Interop;
using Oripix.Core.Services;

namespace Oripix.App;

internal static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        AppUpdater.CleanupOldExecutable();

        if (args.Contains("--self-test", StringComparer.OrdinalIgnoreCase))
        {
            return RunSelfTest();
        }

        BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
        return 0;
    }

    public static AppBuilder BuildAvaloniaApp()
        => AppBuilder.Configure<App>()
            .UsePlatformDetect()
            .WithInterFont()
            .LogToTrace();

    private static int RunSelfTest()
    {
        try
        {
            uint abi = OripixNativeEngine.GetAbiVersion();
            uint caps = OripixNativeEngine.GetCapabilities();
            var (nativeReq, nativeRes) = OripixNativeEngine.GetNativeStructSizes();
            var (managedReq, managedRes) = OripixNativeEngine.GetManagedStructSizes();
            nuint nativeDec = OripixNativeEngine.GetNativeDecodedStructSize();
            int managedDec = OripixNativeEngine.GetManagedDecodedStructSize();

            if (abi != OripixNativeEngine.ExpectedAbiVersion)
            {
                Console.Error.WriteLine($"ABI mismatch: expected {OripixNativeEngine.ExpectedAbiVersion}, got {abi}");
                return 2;
            }

            if (nativeReq != (nuint)managedReq || nativeRes != (nuint)managedRes || nativeDec != (nuint)managedDec)
            {
                Console.Error.WriteLine("Struct size mismatch.");
                return 3;
            }

            byte[] samplePng = CreateSampleRgbaPng(128, 128);
            var pngOut = OripixNativeEngine.Compress(
                samplePng,
                new CompressionOptions { LossyEnabled = true, OptimizationLevel = 2, MaxColors = 128 });
            if (pngOut.Status != NativeStatusCode.Ok || pngOut.Data is null || pngOut.Data.Length >= samplePng.Length)
            {
                Console.Error.WriteLine($"PNG self-test failed: {pngOut.Status} {pngOut.ErrorMessage}");
                return 4;
            }

            var jpegOut = OripixNativeEngine.Compress(
                samplePng,
                new CompressionOptions { OutputFormat = NativeImageFormat.Jpeg, JpegQuality = 82f });
            if (jpegOut.Status != NativeStatusCode.Ok || jpegOut.Data is null)
            {
                Console.Error.WriteLine($"JPEG self-test failed: {jpegOut.Status} {jpegOut.ErrorMessage}");
                return 5;
            }

            var webpOut = OripixNativeEngine.Compress(
                samplePng,
                new CompressionOptions { OutputFormat = NativeImageFormat.WebP, WebPQuality = 80f });
            if (webpOut.Status != NativeStatusCode.Ok || webpOut.Data is null)
            {
                Console.Error.WriteLine($"WebP self-test failed: {webpOut.Status} {webpOut.ErrorMessage}");
                return 6;
            }

            var tiffOut = OripixNativeEngine.Compress(
                samplePng,
                new CompressionOptions { OutputFormat = NativeImageFormat.Tiff, TiffCompression = 0 });
            if (tiffOut.Status != NativeStatusCode.Ok || tiffOut.Data is null)
            {
                Console.Error.WriteLine($"TIFF self-test failed: {tiffOut.Status} {tiffOut.ErrorMessage}");
                return 7;
            }

            var tiffDecoded = OripixNativeEngine.DecodeRgba(tiffOut.Data);
            if (tiffDecoded.Status != NativeStatusCode.Ok || tiffDecoded.RgbaPixels is null || tiffDecoded.Width != 128)
            {
                Console.Error.WriteLine($"TIFF DecodeRgba failed: {tiffDecoded.Status} {tiffDecoded.ErrorMessage}");
                return 8;
            }

            Console.WriteLine(
                $"Oripix self-test OK | ABI={abi} | Caps=0x{caps:X} | 128x128: Src={samplePng.Length}B -> PNG={pngOut.Data.Length}B, JPG={jpegOut.Data.Length}B, WebP={webpOut.Data.Length}B, TIFF={tiffOut.Data.Length}B");
            return 0;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"Self-test exception: {ex}");
            return 1;
        }
    }

    private static byte[] CreateSampleRgbaPng(int width, int height)
    {
        int stride = 1 + width * 4;
        byte[] raw = new byte[stride * height];
        for (int y = 0; y < height; y++)
        {
            int row = y * stride;
            raw[row] = 0;
            for (int x = 0; x < width; x++)
            {
                int px = row + 1 + x * 4;
                raw[px] = (byte)((x * 255 / width) ^ ((x * 7 + y * 13) & 0x3F));
                raw[px + 1] = (byte)((y * 255 / height) ^ ((x * 11 + y * 5) & 0x3F));
                raw[px + 2] = (byte)(((x + y) * 19) & 0xFF);
                raw[px + 3] = (byte)Math.Max(32, (x * 5 + y * 9) & 0xFF);
            }
        }

        using var idat = new MemoryStream();
        using (var zlib = new ZLibStream(idat, CompressionLevel.NoCompression, leaveOpen: true))
        {
            zlib.Write(raw);
        }

        byte[] ihdr = new byte[13];
        BinaryPrimitives.WriteInt32BigEndian(ihdr.AsSpan(0, 4), width);
        BinaryPrimitives.WriteInt32BigEndian(ihdr.AsSpan(4, 4), height);
        ihdr[8] = 8;
        ihdr[9] = 6;

        using var ms = new MemoryStream();
        ms.Write([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
        WriteChunk(ms, "IHDR"u8, ihdr);
        WriteChunk(ms, "IDAT"u8, idat.ToArray());
        WriteChunk(ms, "IEND"u8, []);
        return ms.ToArray();
    }

    private static void WriteChunk(Stream s, ReadOnlySpan<byte> type, ReadOnlySpan<byte> data)
    {
        Span<byte> buf = stackalloc byte[4];
        BinaryPrimitives.WriteInt32BigEndian(buf, data.Length);
        s.Write(buf);
        s.Write(type);
        s.Write(data);

        uint crc = 0xFFFF_FFFFu;
        foreach (byte b in type)
        {
            crc ^= b;
            for (int i = 0; i < 8; i++) crc = (crc >> 1) ^ (0xEDB8_8320u & (uint)-(int)(crc & 1));
        }
        foreach (byte b in data)
        {
            crc ^= b;
            for (int i = 0; i < 8; i++) crc = (crc >> 1) ^ (0xEDB8_8320u & (uint)-(int)(crc & 1));
        }
        BinaryPrimitives.WriteUInt32BigEndian(buf, ~crc);
        s.Write(buf);
    }
}
