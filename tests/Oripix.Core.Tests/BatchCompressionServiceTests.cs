using System.Collections.Concurrent;
using Oripix.Core.Interop;
using Oripix.Core.Models;
using Oripix.Core.Platform;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class BatchCompressionServiceTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-batch-" + Guid.NewGuid().ToString("N")[..8]);

    public BatchCompressionServiceTests()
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
    public async Task RunBatchAsync_SameFolderWithSuffix_ProcessesInParallelAndShrinksAll()
    {
        var inputs = new List<DiscoveredImage>();
        byte[] sample = TestPngBuilder.CreateRgbaTexturedPng(96, 96);

        for (int i = 0; i < 6; i++)
        {
            string p = Path.Combine(_tempDir, $"img_{i}.png");
            await File.WriteAllBytesAsync(p, sample);
            inputs.Add(new DiscoveredImage(p, null, sample.Length));
        }

        var service = new BatchCompressionService(new FakeRecycleService());
        var results = new ConcurrentBag<BatchItemResult>();

        await service.RunBatchAsync(
            inputs,
            new CompressionOptions { LossyEnabled = true, MaxColors = 128 },
            new OutputOptions { Mode = OutputMode.SameFolderWithSuffix, Suffix = "_min" },
            maxDegreeOfParallelism: 3,
            onItemCompleted: results.Add);

        Assert.Equal(6, results.Count);
        foreach (var r in results)
        {
            Assert.Equal(NativeStatusCode.Ok, r.Status);
            Assert.NotNull(r.OutputPath);
            Assert.EndsWith("_min.png", r.OutputPath, StringComparison.OrdinalIgnoreCase);
            Assert.True(File.Exists(r.OutputPath));
            Assert.True(r.OutputBytes < r.OriginalBytes);
        }
    }

    [Fact]
    public async Task RunBatchAsync_OutputFolder_PreservesHierarchyAndTimestamps()
    {
        string inRoot = Path.Combine(_tempDir, "in");
        string nested = Path.Combine(inRoot, "ui", "buttons");
        string outRoot = Path.Combine(_tempDir, "out");
        Directory.CreateDirectory(nested);

        string src = Path.Combine(nested, "btn.png");
        byte[] sample = TestPngBuilder.CreateRgbaTexturedPng(64, 64);
        await File.WriteAllBytesAsync(src, sample);

        var fixedUtc = new DateTime(2024, 5, 10, 12, 30, 0, DateTimeKind.Utc);
        File.SetLastWriteTimeUtc(src, fixedUtc);

        var service = new BatchCompressionService(new FakeRecycleService());
        var results = new List<BatchItemResult>();

        await service.RunBatchAsync(
            [new DiscoveredImage(src, inRoot, sample.Length)],
            new CompressionOptions { LossyEnabled = true },
            new OutputOptions
            {
                Mode = OutputMode.OutputFolder,
                OutputDirectory = outRoot,
                PreserveFolderStructure = true,
                PreserveTimestamps = true,
            },
            maxDegreeOfParallelism: 1,
            onItemCompleted: results.Add);

        var res = Assert.Single(results);
        string expectedOut = Path.Combine(outRoot, "ui", "buttons", "btn.png");
        Assert.Equal(expectedOut, res.OutputPath);
        Assert.True(File.Exists(expectedOut));
        Assert.Equal(fixedUtc, File.GetLastWriteTimeUtc(expectedOut));
    }

    [Fact]
    public async Task RunBatchAsync_OverwriteWithRecycleBackup_RecyclesAndReplacesFile()
    {
        string src = Path.Combine(_tempDir, "target.png");
        byte[] sample = TestPngBuilder.CreateRgbaTexturedPng(96, 96);
        await File.WriteAllBytesAsync(src, sample);

        var recycle = new FakeRecycleService();
        var service = new BatchCompressionService(recycle);
        var results = new List<BatchItemResult>();

        await service.RunBatchAsync(
            [new DiscoveredImage(src, null, sample.Length)],
            new CompressionOptions { LossyEnabled = true },
            new OutputOptions
            {
                Mode = OutputMode.OverwriteOriginal,
                BackupToRecycleBin = true,
            },
            maxDegreeOfParallelism: 1,
            onItemCompleted: results.Add);

        var res = Assert.Single(results);
        Assert.Equal(NativeStatusCode.Ok, res.Status);
        Assert.Equal(src, Assert.Single(recycle.RecycledPaths));
        Assert.True(new FileInfo(src).Length < sample.Length);
    }

    [Fact]
    public async Task RunBatchAsync_FallbackOriginalOnOverwrite_DoesNotRecycle()
    {
        string src = Path.Combine(_tempDir, "tiny.png");
        byte[] optimal = TestPngBuilder.CreateSolidTinyPng();
        await File.WriteAllBytesAsync(src, optimal);

        var recycle = new FakeRecycleService();
        var service = new BatchCompressionService(recycle);
        var results = new List<BatchItemResult>();

        await service.RunBatchAsync(
            [new DiscoveredImage(src, null, optimal.Length)],
            new CompressionOptions { LossyEnabled = false, OptimizationLevel = 6 },
            new OutputOptions
            {
                Mode = OutputMode.OverwriteOriginal,
                BackupToRecycleBin = true,
                KeepOriginalIfLarger = true,
            },
            maxDegreeOfParallelism: 1,
            onItemCompleted: results.Add);

        var res = Assert.Single(results);
        Assert.Equal(NativeStatusCode.FallbackOriginal, res.Status);
        Assert.Empty(recycle.RecycledPaths);
        Assert.Equal(optimal, await File.ReadAllBytesAsync(src));
    }

    private sealed class FakeRecycleService : IFileRecycleService
    {
        public ConcurrentBag<string> RecycledPaths { get; } = [];

        public void MoveToRecycleBin(string filePath)
        {
            RecycledPaths.Add(filePath);
            File.Delete(filePath);
        }
    }
}
