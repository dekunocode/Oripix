using Oripix.Core.Services;

namespace Oripix.App.Services;

public interface IPlatformInteractionService
{
    Task<IReadOnlyList<string>> PickImageFilesAsync();
    Task<IReadOnlyList<string>> PickFoldersAsync();
    Task<string?> PickSingleFolderAsync(string title);
    Task<IReadOnlyList<string>> PasteFromClipboardAsync();
    Task<bool> CopyImageToClipboardAsync(Avalonia.Media.Imaging.Bitmap bitmap, string? filePath = null);
    Task<bool> CopyTextToClipboardAsync(string text);
    void OpenFolderInExplorer(string fileOrFolderPath);
    Task<bool> ConfirmAsync(string title, string message, string confirmText, string cancelText, bool isDestructive = false);
    Task ShowUpdateDialogAsync(
        string currentVersion,
        UpdateReleaseInfo release,
        Func<bool> isBusyChecker,
        Func<IProgress<UpdateProgress>, CancellationToken, Task<UpdateApplyResult>> applyUpdateAsync,
        Action<string?> openOfficialPage,
        Action requestShutdown);
    void ShutdownApplication();
}
