using System.Diagnostics;
using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Platform;

namespace Oripix.Core.Services;

public sealed class BatchCompressionService
{
    private readonly IFileRecycleService _recycleService;

    public BatchCompressionService(IFileRecycleService? recycleService = null)
    {
        _recycleService = recycleService ?? new WindowsRecycleBinService();
    }

    public static int DefaultDegreeOfParallelism => Math.Max(1, Environment.ProcessorCount - 1);

    public async Task RunBatchAsync(
        IReadOnlyList<DiscoveredImage> items,
        CompressionOptions compressionOptions,
        OutputOptions outputOptions,
        int maxDegreeOfParallelism = 0,
        Action<string>? onItemStarted = null,
        Action<BatchItemProgress>? onItemProgress = null,
        Action<BatchItemResult>? onItemCompleted = null,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(items);
        ArgumentNullException.ThrowIfNull(compressionOptions);
        ArgumentNullException.ThrowIfNull(outputOptions);

        if (items.Count == 0)
        {
            return;
        }

        int parallelism = maxDegreeOfParallelism > 0
            ? maxDegreeOfParallelism
            : DefaultDegreeOfParallelism;

        CompressionOptions effectiveOptions = compressionOptions with
        {
            FallbackIfLarger = outputOptions.KeepOriginalIfLarger,
        };

        var parallelOptions = new ParallelOptions
        {
            MaxDegreeOfParallelism = parallelism,
            CancellationToken = cancellationToken,
        };

        await Parallel.ForEachAsync(items, parallelOptions, async (item, ct) =>
        {
            var sw = Stopwatch.StartNew();
            onItemStarted?.Invoke(item.FullPath);

            BatchItemResult result;
            try
            {
                result = await ProcessSingleAsync(
                    item,
                    effectiveOptions,
                    outputOptions,
                    onItemProgress,
                    sw,
                    ct);
            }
            catch (OperationCanceledException)
            {
                result = new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    Status = NativeStatusCode.ErrCancelled,
                    OriginalBytes = item.OriginalSizeBytes,
                    OutputBytes = item.OriginalSizeBytes,
                    Elapsed = sw.Elapsed,
                    ErrorMessage = AppStrings.Current.Get("error.cancelled"),
                    ErrorKey = "error.cancelled",
                };
            }
            catch (InvalidOperationException ex) when (string.Equals(ex.Message, AppStrings.Current.Get("error.output_folder_not_specified"), StringComparison.Ordinal))
            {
                result = new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    Status = NativeStatusCode.ErrInvalidArg,
                    OriginalBytes = item.OriginalSizeBytes,
                    OutputBytes = item.OriginalSizeBytes,
                    Elapsed = sw.Elapsed,
                    ErrorMessage = ex.Message,
                    ErrorKey = "error.output_folder_not_specified",
                };
            }
            catch (Exception ex)
            {
                result = new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    Status = NativeStatusCode.ErrEncodeFailed,
                    OriginalBytes = item.OriginalSizeBytes,
                    OutputBytes = item.OriginalSizeBytes,
                    Elapsed = sw.Elapsed,
                    ErrorMessage = ex.Message,
                };
            }

            onItemCompleted?.Invoke(result);
        });
    }

    private async Task<BatchItemResult> ProcessSingleAsync(
        DiscoveredImage item,
        CompressionOptions compressionOptions,
        OutputOptions outputOptions,
        Action<BatchItemProgress>? onItemProgress,
        Stopwatch sw,
        CancellationToken ct)
    {
        var sourceInfo = new FileInfo(item.FullPath);
        if (!sourceInfo.Exists)
        {
            return new BatchItemResult
            {
                SourcePath = item.FullPath,
                Status = NativeStatusCode.ErrInvalidArg,
                OriginalBytes = item.OriginalSizeBytes,
                OutputBytes = item.OriginalSizeBytes,
                Elapsed = sw.Elapsed,
                ErrorMessage = AppStrings.Current.Get("error.source_not_found"),
                ErrorKey = "error.source_not_found",
            };
        }

        DateTime originalWriteUtc = sourceInfo.LastWriteTimeUtc;
        byte[] inputBytes = await File.ReadAllBytesAsync(item.FullPath, ct);

        IProgress<CompressionProgress>? progressAdapter = onItemProgress is null
            ? null
            : new CallbackProgress(p => onItemProgress(new BatchItemProgress(item.FullPath, p.Stage, p.Percent)));

        CompressionOutput compressed = OripixNativeEngine.Compress(
            inputBytes,
            compressionOptions,
            progressAdapter,
            ct);

        string destPath = OutputPathResolver.Resolve(item, outputOptions, compressed.DetectedFormat);
        bool isOverwrite = string.Equals(destPath, Path.GetFullPath(item.FullPath), StringComparison.OrdinalIgnoreCase);

        switch (compressed.Status)
        {
            case NativeStatusCode.Ok or NativeStatusCode.FallbackLossless when compressed.Data is not null:
                await WriteOutputSafelyAsync(
                    item.FullPath,
                    destPath,
                    isOverwrite,
                    compressed.Data,
                    outputOptions,
                    originalWriteUtc,
                    ct);

                return new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    OutputPath = destPath,
                    Status = compressed.Status,
                    OutputFormat = compressed.DetectedFormat,
                    OriginalBytes = inputBytes.Length,
                    OutputBytes = compressed.Data.Length,
                    Width = compressed.Width,
                    Height = compressed.Height,
                    OriginalColorType = compressed.OriginalColorType,
                    OutputColorType = compressed.OutputColorType,
                    PaletteColors = compressed.PaletteColors,
                    AchievedSsim2 = compressed.AchievedSsim2,
                    SelectedQuality = compressed.SelectedQuality,
                    SelectedColors = compressed.SelectedColors,
                    DecisionFlags = compressed.DecisionFlags,
                    Elapsed = sw.Elapsed,
                };

            case NativeStatusCode.FallbackOriginal:
                if (!isOverwrite)
                {
                    await WriteOutputSafelyAsync(
                        item.FullPath,
                        destPath,
                        isOverwrite: false,
                        inputBytes,
                        outputOptions,
                        originalWriteUtc,
                        ct);
                }

                return new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    OutputPath = destPath,
                    Status = NativeStatusCode.FallbackOriginal,
                    OutputFormat = compressed.DetectedFormat,
                    OriginalBytes = inputBytes.Length,
                    OutputBytes = inputBytes.Length,
                    Width = compressed.Width,
                    Height = compressed.Height,
                    OriginalColorType = compressed.OriginalColorType,
                    OutputColorType = compressed.OutputColorType,
                    PaletteColors = compressed.PaletteColors,
                    AchievedSsim2 = compressed.AchievedSsim2,
                    SelectedQuality = compressed.SelectedQuality,
                    SelectedColors = compressed.SelectedColors,
                    DecisionFlags = compressed.DecisionFlags,
                    Elapsed = sw.Elapsed,
                };

            default:
                return new BatchItemResult
                {
                    SourcePath = item.FullPath,
                    Status = compressed.Status,
                    OutputFormat = compressed.DetectedFormat,
                    OriginalBytes = inputBytes.Length,
                    OutputBytes = inputBytes.Length,
                    Width = compressed.Width,
                    Height = compressed.Height,
                    OriginalColorType = compressed.OriginalColorType,
                    OutputColorType = compressed.OutputColorType,
                    PaletteColors = compressed.PaletteColors,
                    AchievedSsim2 = compressed.AchievedSsim2,
                    SelectedQuality = compressed.SelectedQuality,
                    SelectedColors = compressed.SelectedColors,
                    DecisionFlags = compressed.DecisionFlags,
                    Elapsed = sw.Elapsed,
                    ErrorMessage = compressed.ErrorMessage,
                };
        }
    }

    private async Task WriteOutputSafelyAsync(
        string sourcePath,
        string destPath,
        bool isOverwrite,
        byte[] data,
        OutputOptions options,
        DateTime originalWriteUtc,
        CancellationToken ct)
    {
        string? parent = Path.GetDirectoryName(destPath);
        if (!string.IsNullOrEmpty(parent))
        {
            Directory.CreateDirectory(parent);
        }

        if (isOverwrite)
        {
            string tempPath = $"{destPath}.oripix.{Guid.NewGuid():N}.tmp";
            try
            {
                await File.WriteAllBytesAsync(tempPath, data, ct);

                if (options.BackupToRecycleBin)
                {
                    _recycleService.MoveToRecycleBin(sourcePath);
                }

                File.Move(tempPath, destPath, overwrite: true);
            }
            catch
            {
                try
                {
                    if (File.Exists(tempPath))
                    {
                        File.Delete(tempPath);
                    }
                }
                catch
                {
                    // Best-effort temp cleanup.
                }

                throw;
            }
        }
        else
        {
            await File.WriteAllBytesAsync(destPath, data, ct);
        }

        if (options.PreserveTimestamps)
        {
            File.SetLastWriteTimeUtc(destPath, originalWriteUtc);
        }
    }

    private sealed class CallbackProgress(Action<CompressionProgress> callback) : IProgress<CompressionProgress>
    {
        public void Report(CompressionProgress value) => callback(value);
    }
}
