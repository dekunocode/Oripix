using System.Buffers.Binary;
using System.IO.Compression;
using System.Text;

namespace Oripix.Core.Tests;

internal static class TestPngBuilder
{
    private static readonly byte[] PngSignature = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

    public static byte[] CreateRgbaTexturedPng(int width, int height, CompressionLevel level = CompressionLevel.NoCompression)
    {
        int stride = 1 + width * 4;
        byte[] rawScanlines = new byte[stride * height];
        for (int y = 0; y < height; y++)
        {
            int rowStart = y * stride;
            rawScanlines[rowStart] = 0; // Filter None
            for (int x = 0; x < width; x++)
            {
                int px = rowStart + 1 + x * 4;
                rawScanlines[px] = (byte)((x * 255 / Math.Max(1, width)) ^ ((x * 7 + y * 13) & 0x3F));
                rawScanlines[px + 1] = (byte)((y * 255 / Math.Max(1, height)) ^ ((x * 11 + y * 5) & 0x3F));
                rawScanlines[px + 2] = (byte)(((x + y) * 19) & 0xFF);
                rawScanlines[px + 3] = (byte)Math.Max(32, (x * 5 + y * 9) & 0xFF);
            }
        }

        return EncodePngFromScanlines(width, height, colorType: 6, bitDepth: 8, rawScanlines, level);
    }

    public static byte[] CreateSolidTinyPng()
    {
        byte[] rawScanlines = [0, 0]; // 1x1 Grayscale 8-bit
        return EncodePngFromScanlines(1, 1, colorType: 0, bitDepth: 8, rawScanlines, CompressionLevel.SmallestSize);
    }

    public static byte[] CreatePhotoLikePng(int width, int height, CompressionLevel level = CompressionLevel.Fastest)
    {
        int stride = 1 + width * 4;
        byte[] rawScanlines = new byte[stride * height];
        for (int y = 0; y < height; y++)
        {
            int rowStart = y * stride;
            rawScanlines[rowStart] = 0;
            double fy = y / Math.Max(1.0, height);
            for (int x = 0; x < width; x++)
            {
                double fx = x / Math.Max(1.0, width);
                double wave = Math.Sin(fx * 14.0) * Math.Cos(fy * 11.0) * 45.0;
                int r = Math.Clamp((int)(110 + fx * 110.0 + wave), 0, 255);
                int g = Math.Clamp((int)(90 + fy * 120.0 - wave * 0.5), 0, 255);
                int b = Math.Clamp((int)(130 + (fx - fy) * 60.0 + wave / 3.0), 0, 255);

                int px = rowStart + 1 + x * 4;
                rawScanlines[px] = (byte)r;
                rawScanlines[px + 1] = (byte)g;
                rawScanlines[px + 2] = (byte)b;
                rawScanlines[px + 3] = 255;
            }
        }

        return EncodePngFromScanlines(width, height, colorType: 6, bitDepth: 8, rawScanlines, level);
    }

    private static byte[] EncodePngFromScanlines(
        int width,
        int height,
        byte colorType,
        byte bitDepth,
        byte[] rawScanlines,
        CompressionLevel level)
    {
        using var idatStream = new MemoryStream();
        using (var zlib = new ZLibStream(idatStream, level, leaveOpen: true))
        {
            zlib.Write(rawScanlines);
        }

        byte[] ihdr = new byte[13];
        BinaryPrimitives.WriteInt32BigEndian(ihdr.AsSpan(0, 4), width);
        BinaryPrimitives.WriteInt32BigEndian(ihdr.AsSpan(4, 4), height);
        ihdr[8] = bitDepth;
        ihdr[9] = colorType;
        ihdr[10] = 0;
        ihdr[11] = 0;
        ihdr[12] = 0;

        using var ms = new MemoryStream();
        ms.Write(PngSignature);
        WriteChunk(ms, "IHDR"u8, ihdr);
        WriteChunk(ms, "IDAT"u8, idatStream.ToArray());
        WriteChunk(ms, "IEND"u8, []);
        return ms.ToArray();
    }

    private static void WriteChunk(Stream stream, ReadOnlySpan<byte> type, ReadOnlySpan<byte> data)
    {
        Span<byte> lenBytes = stackalloc byte[4];
        BinaryPrimitives.WriteInt32BigEndian(lenBytes, data.Length);
        stream.Write(lenBytes);
        stream.Write(type);
        stream.Write(data);

        uint crc = ComputeCrc32(type, data);
        Span<byte> crcBytes = stackalloc byte[4];
        BinaryPrimitives.WriteUInt32BigEndian(crcBytes, crc);
        stream.Write(crcBytes);
    }

    private static uint ComputeCrc32(ReadOnlySpan<byte> type, ReadOnlySpan<byte> data)
    {
        uint crc = 0xFFFF_FFFFu;
        crc = UpdateCrc(crc, type);
        crc = UpdateCrc(crc, data);
        return ~crc;
    }

    private static uint UpdateCrc(uint crc, ReadOnlySpan<byte> bytes)
    {
        foreach (byte b in bytes)
        {
            crc ^= b;
            for (int i = 0; i < 8; i++)
            {
                uint mask = (uint)-(int)(crc & 1);
                crc = (crc >> 1) ^ (0xEDB8_8320u & mask);
            }
        }
        return crc;
    }
}
