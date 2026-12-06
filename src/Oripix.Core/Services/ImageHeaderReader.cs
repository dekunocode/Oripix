using System.Buffers.Binary;
using Oripix.Core.Interop;

namespace Oripix.Core.Services;

public readonly record struct ImageHeaderInfo(uint Width, uint Height, NativeImageFormat Format);

public static class ImageHeaderReader
{
    private const int MaxHeaderProbeBytes = 65536;

    public static bool TryRead(string filePath, out ImageHeaderInfo info)
    {
        info = default;
        if (string.IsNullOrWhiteSpace(filePath))
        {
            return false;
        }

        try
        {
            using var fs = new FileStream(filePath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
            int toRead = (int)Math.Min(fs.Length, MaxHeaderProbeBytes);
            if (toRead < 8)
            {
                return false;
            }

            byte[] buf = new byte[toRead];
            int totalRead = 0;
            while (totalRead < toRead)
            {
                int n = fs.Read(buf, totalRead, toRead - totalRead);
                if (n <= 0)
                {
                    break;
                }
                totalRead += n;
            }

            return TryRead(buf.AsSpan(0, totalRead), out info);
        }
        catch
        {
            return false;
        }
    }

    public static bool TryRead(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 8)
        {
            return false;
        }

        if (TryReadPng(data, out info)) return true;
        if (TryReadJpeg(data, out info)) return true;
        if (TryReadWebP(data, out info)) return true;
        if (TryReadGif(data, out info)) return true;
        if (TryReadBmp(data, out info)) return true;
        if (TryReadTiff(data, out info)) return true;

        return false;
    }

    private static bool TryReadPng(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        ReadOnlySpan<byte> sig = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        if (data.Length < 24 || !data[..8].SequenceEqual(sig))
        {
            return false;
        }

        if (data[12] != (byte)'I' || data[13] != (byte)'H' || data[14] != (byte)'D' || data[15] != (byte)'R')
        {
            return false;
        }

        uint w = BinaryPrimitives.ReadUInt32BigEndian(data.Slice(16, 4));
        uint h = BinaryPrimitives.ReadUInt32BigEndian(data.Slice(20, 4));
        if (w == 0 || h == 0)
        {
            return false;
        }

        info = new ImageHeaderInfo(w, h, NativeImageFormat.Png);
        return true;
    }

    private static bool TryReadGif(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 10)
        {
            return false;
        }

        bool isGif = data[..6].SequenceEqual("GIF87a"u8) || data[..6].SequenceEqual("GIF89a"u8);
        if (!isGif)
        {
            return false;
        }

        uint w = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(6, 2));
        uint h = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(8, 2));
        if (w == 0 || h == 0)
        {
            return false;
        }

        info = new ImageHeaderInfo(w, h, NativeImageFormat.Gif);
        return true;
    }

    private static bool TryReadBmp(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 26 || data[0] != (byte)'B' || data[1] != (byte)'M')
        {
            return false;
        }

        uint dibSize = BinaryPrimitives.ReadUInt32LittleEndian(data.Slice(14, 4));
        uint w;
        uint h;
        if (dibSize == 12)
        {
            w = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(18, 2));
            h = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(20, 2));
        }
        else
        {
            int rawW = BinaryPrimitives.ReadInt32LittleEndian(data.Slice(18, 4));
            int rawH = BinaryPrimitives.ReadInt32LittleEndian(data.Slice(22, 4));
            if (rawW <= 0 || rawH == 0)
            {
                return false;
            }
            w = (uint)rawW;
            h = (uint)Math.Abs((long)rawH);
        }

        if (w == 0 || h == 0)
        {
            return false;
        }

        info = new ImageHeaderInfo(w, h, NativeImageFormat.Bmp);
        return true;
    }

    private static bool TryReadWebP(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 24 || !data[..4].SequenceEqual("RIFF"u8) || !data[8..12].SequenceEqual("WEBP"u8))
        {
            return false;
        }

        ReadOnlySpan<byte> chunkId = data.Slice(12, 4);
        if (chunkId.SequenceEqual("VP8X"u8) && data.Length >= 30)
        {
            uint w = 1u + (data[24] | ((uint)data[25] << 8) | ((uint)data[26] << 16));
            uint h = 1u + (data[27] | ((uint)data[28] << 8) | ((uint)data[29] << 16));
            if (w > 0 && h > 0)
            {
                info = new ImageHeaderInfo(w, h, NativeImageFormat.WebP);
                return true;
            }
        }
        else if (chunkId.SequenceEqual("VP8L"u8) && data.Length >= 25 && data[20] == 0x2F)
        {
            uint bits = BinaryPrimitives.ReadUInt32LittleEndian(data.Slice(21, 4));
            uint w = (bits & 0x3FFFu) + 1u;
            uint h = ((bits >> 14) & 0x3FFFu) + 1u;
            info = new ImageHeaderInfo(w, h, NativeImageFormat.WebP);
            return true;
        }
        else if (chunkId.SequenceEqual("VP8 "u8) && data.Length >= 30)
        {
            if (data[23] == 0x9D && data[24] == 0x01 && data[25] == 0x2A)
            {
                uint w = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(26, 2)) & 0x3FFFu;
                uint h = BinaryPrimitives.ReadUInt16LittleEndian(data.Slice(28, 2)) & 0x3FFFu;
                if (w > 0 && h > 0)
                {
                    info = new ImageHeaderInfo(w, h, NativeImageFormat.WebP);
                    return true;
                }
            }
        }

        return false;
    }

    private static bool TryReadJpeg(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 4 || data[0] != 0xFF || data[1] != 0xD8)
        {
            return false;
        }

        int i = 2;
        while (i + 1 < data.Length)
        {
            if (data[i] != 0xFF)
            {
                i++;
                continue;
            }

            while (i < data.Length && data[i] == 0xFF)
            {
                i++;
            }

            if (i >= data.Length)
            {
                break;
            }

            byte marker = data[i];
            i++;

            if (marker is 0x00 or 0x01 || (marker >= 0xD0 && marker <= 0xD9))
            {
                if (marker == 0xD9) break;
                continue;
            }

            if (marker == 0xDA) // SOS
            {
                break;
            }

            if (i + 2 > data.Length)
            {
                break;
            }

            int segLen = BinaryPrimitives.ReadUInt16BigEndian(data.Slice(i, 2));
            if (segLen < 2 || i + segLen > data.Length)
            {
                break;
            }

            bool isSof = marker is (>= 0xC0 and <= 0xC3) or (>= 0xC5 and <= 0xC7) or (>= 0xC9 and <= 0xCB) or (>= 0xCD and <= 0xCF);
            if (isSof && segLen >= 7 && i + 7 <= data.Length)
            {
                uint h = BinaryPrimitives.ReadUInt16BigEndian(data.Slice(i + 3, 2));
                uint w = BinaryPrimitives.ReadUInt16BigEndian(data.Slice(i + 5, 2));
                if (w > 0 && h > 0)
                {
                    info = new ImageHeaderInfo(w, h, NativeImageFormat.Jpeg);
                    return true;
                }
            }

            i += segLen;
        }

        return false;
    }

    private static bool TryReadTiff(ReadOnlySpan<byte> data, out ImageHeaderInfo info)
    {
        info = default;
        if (data.Length < 8)
        {
            return false;
        }

        bool littleEndian = data[..4].SequenceEqual("II*\0"u8);
        bool bigEndian = data[..4].SequenceEqual("MM\0*"u8);
        if (!littleEndian && !bigEndian)
        {
            return false;
        }

        uint ifdOffset = ReadU32(data.Slice(4, 4), littleEndian);
        if (ifdOffset > int.MaxValue - 2 || (int)ifdOffset + 2 > data.Length)
        {
            return false;
        }

        int pos = (int)ifdOffset;
        ushort count = ReadU16(data.Slice(pos, 2), littleEndian);
        pos += 2;

        uint width = 0;
        uint height = 0;

        for (int e = 0; e < count; e++)
        {
            if (pos + 12 > data.Length)
            {
                break;
            }

            ushort tag = ReadU16(data.Slice(pos, 2), littleEndian);
            ushort type = ReadU16(data.Slice(pos + 2, 2), littleEndian);
            uint valCount = ReadU32(data.Slice(pos + 4, 4), littleEndian);

            if ((tag == 256 || tag == 257) && valCount == 1)
            {
                uint val = type switch
                {
                    3 => ReadU16(data.Slice(pos + 8, 2), littleEndian), // SHORT
                    4 => ReadU32(data.Slice(pos + 8, 4), littleEndian), // LONG
                    _ => 0,
                };

                if (tag == 256) width = val;
                else height = val;

                if (width > 0 && height > 0)
                {
                    info = new ImageHeaderInfo(width, height, NativeImageFormat.Tiff);
                    return true;
                }
            }

            pos += 12;
        }

        return false;
    }

    private static ushort ReadU16(ReadOnlySpan<byte> s, bool littleEndian) =>
        littleEndian ? BinaryPrimitives.ReadUInt16LittleEndian(s) : BinaryPrimitives.ReadUInt16BigEndian(s);

    private static uint ReadU32(ReadOnlySpan<byte> s, bool littleEndian) =>
        littleEndian ? BinaryPrimitives.ReadUInt32LittleEndian(s) : BinaryPrimitives.ReadUInt32BigEndian(s);
}
