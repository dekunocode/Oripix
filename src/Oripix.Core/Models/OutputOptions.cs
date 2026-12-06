namespace Oripix.Core.Models;

public enum OutputMode
{
    SameFolderWithSuffix = 0,
    OutputFolder = 1,
    OverwriteOriginal = 2,
}

public sealed record OutputOptions
{
    public OutputMode Mode { get; init; } = OutputMode.SameFolderWithSuffix;
    public string OutputDirectory { get; init; } = string.Empty;
    public bool PreserveFolderStructure { get; init; } = true;
    public string Suffix { get; init; } = "_min";
    public bool BackupToRecycleBin { get; init; } = true;
    public bool PreserveTimestamps { get; init; } = true;
    public bool KeepOriginalIfLarger { get; init; } = true;
}
