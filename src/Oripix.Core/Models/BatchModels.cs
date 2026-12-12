using Oripix.Core.Interop;

namespace Oripix.Core.Models;

public sealed record DiscoveredImage(
    string FullPath,
    string? BaseRootDirectory,
    long OriginalSizeBytes,
    bool IsClipboardStaging = false);

public readonly record struct BatchItemProgress(
    string SourcePath,
    uint Stage,
    byte Percent);

public sealed record BatchItemResult
{
    public required string SourcePath { get; init; }
    public string? OutputPath { get; init; }
    public required NativeStatusCode Status { get; init; }
    public NativeImageFormat OutputFormat { get; init; } = NativeImageFormat.Auto;
    public long OriginalBytes { get; init; }
    public long OutputBytes { get; init; }
    public uint Width { get; init; }
    public uint Height { get; init; }
    public NativeColorType OriginalColorType { get; init; }
    public NativeColorType OutputColorType { get; init; }
    public ushort PaletteColors { get; init; }
    public float? AchievedSsim2 { get; init; }
    public float? SelectedQuality { get; init; }
    public ushort SelectedColors { get; init; }
    public NativeDecisionFlags DecisionFlags { get; init; }
    public TimeSpan Elapsed { get; init; }
    public string? ErrorMessage { get; init; }
    public string? ErrorKey { get; init; }
}
