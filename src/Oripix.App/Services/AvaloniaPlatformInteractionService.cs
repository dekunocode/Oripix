using System.Diagnostics;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;
using Oripix.Core.Localization;

namespace Oripix.App.Services;

public sealed class AvaloniaPlatformInteractionService(Window owner) : IPlatformInteractionService
{
    public async Task<IReadOnlyList<string>> PickImageFilesAsync()
    {
        AppStrings loc = AppStrings.Current;
        var allType = new FilePickerFileType(loc.T("対応画像 (PNG, JPEG, WebP, TIFF, BMP, GIF)", "Supported Images (PNG, JPEG, WebP, TIFF, BMP, GIF)"))
        {
            Patterns = ["*.png", "*.jpg", "*.jpeg", "*.jfif", "*.webp", "*.tif", "*.tiff", "*.bmp", "*.gif"],
        };
        var pngType = new FilePickerFileType(loc.T("PNG 画像", "PNG Image")) { Patterns = ["*.png"] };
        var jpegType = new FilePickerFileType(loc.T("JPEG 画像", "JPEG Image")) { Patterns = ["*.jpg", "*.jpeg", "*.jfif"] };
        var webpType = new FilePickerFileType(loc.T("WebP 画像", "WebP Image")) { Patterns = ["*.webp"] };
        var tiffType = new FilePickerFileType(loc.T("TIFF 画像", "TIFF Image")) { Patterns = ["*.tif", "*.tiff"] };

        var files = await owner.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = loc.T("圧縮する画像を選択", "Select Images to Compress"),
            AllowMultiple = true,
            FileTypeFilter =
            [
                allType,
                pngType,
                jpegType,
                webpType,
                tiffType,
                FilePickerFileTypes.All,
            ],
        });

        return ExtractLocalPaths(files);
    }

    public async Task<IReadOnlyList<string>> PickFoldersAsync()
    {
        var folders = await owner.StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = AppStrings.Current.T("圧縮するフォルダを選択", "Select Folders to Compress"),
            AllowMultiple = true,
        });

        return ExtractLocalPaths(folders);
    }

    public async Task<string?> PickSingleFolderAsync(string title)
    {
        var folders = await owner.StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = title,
            AllowMultiple = false,
        });

        return ExtractLocalPaths(folders).FirstOrDefault();
    }

    public async Task<IReadOnlyList<string>> PasteFromClipboardAsync()
    {
        IClipboard? clipboard = TopLevel.GetTopLevel(owner)?.Clipboard;
        if (clipboard is null)
        {
            return [];
        }

        using var dataTransfer = await clipboard.TryGetDataAsync();
        if (dataTransfer is not null)
        {
            var storageItems = await dataTransfer.TryGetFilesAsync();
            if (storageItems is not null)
            {
                var paths = ExtractLocalPaths(storageItems);
                if (paths.Count > 0)
                {
                    return paths;
                }
            }
        }

        using var bitmap = await clipboard.TryGetBitmapAsync();
        if (bitmap is not null)
        {
            string stagingDir = Path.Combine(Path.GetTempPath(), "Oripix", "Clipboard");
            Directory.CreateDirectory(stagingDir);
            string fileName = $"clipboard_{DateTime.Now:yyyyMMdd_HHmmss_fff}.png";
            string filePath = Path.Combine(stagingDir, fileName);
            bitmap.Save(filePath, new PngBitmapEncoderOptions());
            return [filePath];
        }

        return [];
    }

    public async Task<bool> CopyImageToClipboardAsync(Bitmap bitmap, string? filePath = null)
    {
        IClipboard? clipboard = TopLevel.GetTopLevel(owner)?.Clipboard;
        if (clipboard is null)
        {
            return false;
        }

        try
        {
            if (!string.IsNullOrWhiteSpace(filePath) && File.Exists(filePath))
            {
                IStorageFile? storageFile = await owner.StorageProvider.TryGetFileFromPathAsync(filePath);
                if (storageFile is not null)
                {
                    var transfer = new DataTransfer();
                    var fileItem = new DataTransferItem();
                    fileItem.Set(DataFormat.File, storageFile);
                    transfer.Add(fileItem);

                    var bmpItem = new DataTransferItem();
                    bmpItem.Set(DataFormat.Bitmap, bitmap);
                    transfer.Add(bmpItem);

                    await clipboard.SetDataAsync(transfer);
                    await clipboard.FlushAsync();
                    return true;
                }
            }
        }
        catch
        {
            // Fallback to plain bitmap clipboard write below.
        }

        try
        {
            await clipboard.SetBitmapAsync(bitmap);
            await clipboard.FlushAsync();
            return true;
        }
        catch
        {
            return false;
        }
    }

    public void OpenFolderInExplorer(string fileOrFolderPath)
    {
        if (string.IsNullOrWhiteSpace(fileOrFolderPath))
        {
            return;
        }

        string fullPath = Path.GetFullPath(fileOrFolderPath);
        if (File.Exists(fullPath))
        {
            Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{fullPath}\"")
            {
                UseShellExecute = true,
            });
            return;
        }

        string? dir = Directory.Exists(fullPath) ? fullPath : Path.GetDirectoryName(fullPath);
        if (!string.IsNullOrEmpty(dir) && Directory.Exists(dir))
        {
            Process.Start(new ProcessStartInfo("explorer.exe", $"\"{dir}\"")
            {
                UseShellExecute = true,
            });
        }
    }

    private static List<string> ExtractLocalPaths(IEnumerable<IStorageItem> items)
    {
        var paths = new List<string>();
        foreach (IStorageItem item in items)
        {
            string? local = item.TryGetLocalPath() ?? (item.Path.IsFile ? item.Path.LocalPath : null);
            if (!string.IsNullOrWhiteSpace(local))
            {
                paths.Add(local);
            }
        }

        return paths;
    }
}
