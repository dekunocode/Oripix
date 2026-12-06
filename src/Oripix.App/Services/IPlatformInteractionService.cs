namespace Oripix.App.Services;

public interface IPlatformInteractionService
{
    Task<IReadOnlyList<string>> PickImageFilesAsync();
    Task<IReadOnlyList<string>> PickFoldersAsync();
    Task<string?> PickSingleFolderAsync(string title);
    Task<IReadOnlyList<string>> PasteFromClipboardAsync();
    Task<bool> CopyImageToClipboardAsync(Avalonia.Media.Imaging.Bitmap bitmap, string? filePath = null);
    void OpenFolderInExplorer(string fileOrFolderPath);
}
