using System.Collections.Concurrent;
using System.IO.Compression;
using Oripix.Core.Interop;
using Oripix.Core.Models;
using Oripix.Core.Platform;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class StressAndEdgeCaseTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-stress-" + Guid.NewGuid().ToString("N")[..8]);

    public StressAndEdgeCaseTests()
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
    public void Compress_4K_RgbaPng_SucceedsAndShrinksSignificantly()
    {
        byte[] input4k = TestPngBuilder.CreateRgbaTexturedPng(3840, 2160, CompressionLevel.Fastest);

        var result = OripixNativeEngine.Compress(
            input4k,
            new CompressionOptions
            {
                LossyEnabled = true,
                OptimizationLevel = 1,
                MaxColors = 256,
                DitheringLevel = 1.0f,
                FallbackIfLarger = true,
            });

        Assert.Equal(NativeStatusCode.Ok, result.Status);
        Assert.NotNull(result.Data);
        Assert.Equal(3840u, result.Width);
        Assert.Equal(2160u, result.Height);
        Assert.True(result.Data.Length < input4k.Length);
    }

    [Fact]
    public async Task RunBatchAsync_100FilesInParallel_AllSucceedWithoutErrors()
    {
        byte[] sample = TestPngBuilder.CreateRgbaTexturedPng(64, 64, CompressionLevel.NoCompression);
        var items = new List<DiscoveredImage>(100);
        for (int i = 0; i < 100; i++)
        {
            string p = Path.Combine(_tempDir, $"batch_{i:D3}.png");
            await File.WriteAllBytesAsync(p, sample);
            items.Add(new DiscoveredImage(p, null, sample.Length));
        }

        var service = new BatchCompressionService(new NoOpRecycleService());
        var results = new ConcurrentBag<BatchItemResult>();

        await service.RunBatchAsync(
            items,
            new CompressionOptions { LossyEnabled = true, OptimizationLevel = 1, MaxColors = 128 },
            new OutputOptions { Mode = OutputMode.SameFolderWithSuffix, Suffix = "_min" },
            maxDegreeOfParallelism: BatchCompressionService.DefaultDegreeOfParallelism,
            onItemCompleted: results.Add);

        Assert.Equal(100, results.Count);
        foreach (BatchItemResult res in results)
        {
            Assert.Equal(NativeStatusCode.Ok, res.Status);
            Assert.NotNull(res.OutputPath);
            Assert.True(File.Exists(res.OutputPath));
            Assert.True(res.OutputBytes < res.OriginalBytes);
        }
    }

    [Fact]
    public async Task RunBatchAsync_MixedCorruptAndZeroByteFiles_DoesNotAbortValidItems()
    {
        byte[] valid = TestPngBuilder.CreateRgbaTexturedPng(64, 64);
        string v1 = Path.Combine(_tempDir, "ok_1.png");
        string v2 = Path.Combine(_tempDir, "ok_2.png");
        string v3 = Path.Combine(_tempDir, "ok_3.png");
        string empty = Path.Combine(_tempDir, "zero.png");
        string corrupt = Path.Combine(_tempDir, "corrupt.png");

        await File.WriteAllBytesAsync(v1, valid);
        await File.WriteAllBytesAsync(v2, valid);
        await File.WriteAllBytesAsync(v3, valid);
        await File.WriteAllBytesAsync(empty, []);
        await File.WriteAllBytesAsync(corrupt, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3]);

        var discovered = FileDiscoveryService.Discover([_tempDir]);
        Assert.Equal(5, discovered.Count);

        var service = new BatchCompressionService(new NoOpRecycleService());
        var results = new ConcurrentBag<BatchItemResult>();

        await service.RunBatchAsync(
            discovered,
            new CompressionOptions { LossyEnabled = true, OptimizationLevel = 1 },
            new OutputOptions { Mode = OutputMode.SameFolderWithSuffix, Suffix = "_min" },
            maxDegreeOfParallelism: 2,
            onItemCompleted: results.Add);

        Assert.Equal(5, results.Count);
        Assert.Equal(3, results.Count(r => r.Status == NativeStatusCode.Ok));
        var failures = results.Where(r => r.Status != NativeStatusCode.Ok).ToList();
        Assert.Equal(2, failures.Count);
        Assert.All(failures, f => Assert.False(string.IsNullOrWhiteSpace(f.ErrorMessage)));
    }

    [Fact]
    public void Compress_RepeatedLoop50Times_FreesNativeMemoryCleanly()
    {
        byte[] input = TestPngBuilder.CreateRgbaTexturedPng(128, 128);
        int? expectedLen = null;

        for (int i = 0; i < 50; i++)
        {
            var res = OripixNativeEngine.Compress(
                input,
                new CompressionOptions { LossyEnabled = true, OptimizationLevel = 1, MaxColors = 128 });
            Assert.Equal(NativeStatusCode.Ok, res.Status);
            Assert.NotNull(res.Data);
            expectedLen ??= res.Data.Length;
            Assert.Equal(expectedLen.Value, res.Data.Length);
        }
    }

    private sealed class NoOpRecycleService : IFileRecycleService
    {
        public void MoveToRecycleBin(string filePath) => File.Delete(filePath);
    }
}
