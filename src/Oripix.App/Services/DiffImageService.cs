using Avalonia;
using Avalonia.Media.Imaging;
using Avalonia.Platform;

namespace Oripix.App.Services;

public readonly record struct DiffMetrics(
    double ChangedPixelPercent,
    byte MaxChannelDelta,
    double MeanAbsoluteError);

public sealed record DiffResult(
    WriteableBitmap Bitmap,
    DiffMetrics Metrics);

public static class DiffImageService
{
    public static unsafe DiffResult GenerateDiff(Bitmap before, Bitmap after)
    {
        int w = Math.Min(before.PixelSize.Width, after.PixelSize.Width);
        int h = Math.Min(before.PixelSize.Height, after.PixelSize.Height);
        if (w <= 0 || h <= 0)
        {
            var empty = new WriteableBitmap(
                new PixelSize(1, 1),
                new Vector(96, 96),
                PixelFormat.Bgra8888,
                AlphaFormat.Unpremul);
            return new DiffResult(empty, new DiffMetrics(0, 0, 0));
        }

        var size = new PixelSize(w, h);
        var dpi = new Vector(96, 96);

        using var beforeWb = new WriteableBitmap(size, dpi, PixelFormat.Bgra8888, AlphaFormat.Unpremul);
        using var afterWb = new WriteableBitmap(size, dpi, PixelFormat.Bgra8888, AlphaFormat.Unpremul);
        var diffWb = new WriteableBitmap(size, dpi, PixelFormat.Bgra8888, AlphaFormat.Unpremul);

        using (var fbBefore = beforeWb.Lock())
        using (var fbAfter = afterWb.Lock())
        using (var fbDiff = diffWb.Lock())
        {
            before.CopyPixels(new PixelRect(0, 0, w, h), fbBefore.Address, fbBefore.RowBytes * h, fbBefore.RowBytes);
            after.CopyPixels(new PixelRect(0, 0, w, h), fbAfter.Address, fbAfter.RowBytes * h, fbAfter.RowBytes);

            byte* pBeforeBase = (byte*)fbBefore.Address;
            byte* pAfterBase = (byte*)fbAfter.Address;
            byte* pDiffBase = (byte*)fbDiff.Address;

            long totalPixels = (long)w * h;
            long changedPixels = 0;
            byte maxDelta = 0;
            long sumDelta = 0;

            for (int y = 0; y < h; y++)
            {
                byte* rowB = pBeforeBase + y * fbBefore.RowBytes;
                byte* rowA = pAfterBase + y * fbAfter.RowBytes;
                byte* rowD = pDiffBase + y * fbDiff.RowBytes;

                for (int x = 0; x < w; x++)
                {
                    int idx = x * 4;
                    int db = Math.Abs(rowB[idx] - rowA[idx]);
                    int dg = Math.Abs(rowB[idx + 1] - rowA[idx + 1]);
                    int dr = Math.Abs(rowB[idx + 2] - rowA[idx + 2]);
                    int da = Math.Abs(rowB[idx + 3] - rowA[idx + 3]);

                    int pixelMax = Math.Max(Math.Max(db, dg), Math.Max(dr, da));
                    sumDelta += db + dg + dr + da;

                    if (pixelMax > 0)
                    {
                        changedPixels++;
                        if (pixelMax > maxDelta)
                        {
                            maxDelta = (byte)pixelMax;
                        }

                        int v = Math.Min(255, pixelMax * 8);
                        if (v < 128)
                        {
                            // Cyan -> Amber
                            double t = v / 127.0;
                            rowD[idx] = (byte)(220 * (1.0 - t));         // B
                            rowD[idx + 1] = (byte)(210 + 20 * t);       // G
                            rowD[idx + 2] = (byte)(40 + 215 * t);       // R
                        }
                        else
                        {
                            // Amber -> Magenta/Red
                            double t = (v - 128) / 127.0;
                            rowD[idx] = (byte)(140 * t);                // B
                            rowD[idx + 1] = (byte)(230 * (1.0 - t));    // G
                            rowD[idx + 2] = 255;                        // R
                        }
                        rowD[idx + 3] = 255;
                    }
                    else
                    {
                        // Calm dark neutral background for identical pixels
                        rowD[idx] = 30;
                        rowD[idx + 1] = 22;
                        rowD[idx + 2] = 18;
                        rowD[idx + 3] = 255;
                    }
                }
            }

            double changedPct = totalPixels > 0 ? (double)changedPixels / totalPixels * 100.0 : 0.0;
            double mae = totalPixels > 0 ? (double)sumDelta / (totalPixels * 4.0) : 0.0;
            return new DiffResult(diffWb, new DiffMetrics(changedPct, maxDelta, mae));
        }
    }
}
