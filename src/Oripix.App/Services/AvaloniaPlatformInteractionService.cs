using System.Diagnostics;
using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;
using Oripix.Core.Localization;

namespace Oripix.App.Services;

public sealed class AvaloniaPlatformInteractionService(Window owner) : IPlatformInteractionService
{
    public async Task<IReadOnlyList<string>> PickImageFilesAsync()
    {
        AppStrings loc = AppStrings.Current;
        var allType = new FilePickerFileType(loc.Get("dialog.filter_all_images"))
        {
            Patterns = ["*.png", "*.jpg", "*.jpeg", "*.jfif", "*.webp", "*.tif", "*.tiff", "*.bmp", "*.gif"],
        };
        var pngType = new FilePickerFileType(loc.Get("dialog.filter_png")) { Patterns = ["*.png"] };
        var jpegType = new FilePickerFileType(loc.Get("dialog.filter_jpeg")) { Patterns = ["*.jpg", "*.jpeg", "*.jfif"] };
        var webpType = new FilePickerFileType(loc.Get("dialog.filter_webp")) { Patterns = ["*.webp"] };
        var tiffType = new FilePickerFileType(loc.Get("dialog.filter_tiff")) { Patterns = ["*.tif", "*.tiff"] };

        var files = await owner.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = loc.Get("dialog.select_images_title"),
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
            Title = AppStrings.Current.Get("dialog.select_folders_title"),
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

    public async Task<bool> CopyTextToClipboardAsync(string text)
    {
        if (string.IsNullOrEmpty(text))
        {
            return false;
        }

        IClipboard? clipboard = TopLevel.GetTopLevel(owner)?.Clipboard;
        if (clipboard is null)
        {
            return false;
        }

        try
        {
            await clipboard.SetTextAsync(text);
            await clipboard.FlushAsync();
            return true;
        }
        catch
        {
            return false;
        }
    }

    public async Task<bool> ConfirmAsync(
        string title,
        string message,
        string confirmText,
        string cancelText,
        bool isDestructive = false)
    {
        var dialog = new Window
        {
            Title = title,
            Width = 430,
            SizeToContent = SizeToContent.Height,
            CanResize = false,
            ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.CenterOwner,
            FontFamily = FontFamily.Parse(AppStrings.Current.FontFamilyName),
            Icon = owner.Icon,
        };

        var cancelButton = new Button
        {
            Content = cancelText,
            Padding = new Thickness(14, 6),
            MinWidth = 92,
            HorizontalContentAlignment = HorizontalAlignment.Center,
            IsCancel = true,
            IsDefault = isDestructive,
        };
        AutomationProperties.SetName(cancelButton, cancelText);

        var confirmButton = new Button
        {
            Content = confirmText,
            Padding = new Thickness(14, 6),
            MinWidth = 92,
            HorizontalContentAlignment = HorizontalAlignment.Center,
            FontWeight = FontWeight.SemiBold,
            IsDefault = !isDestructive,
        };
        AutomationProperties.SetName(confirmButton, confirmText);

        if (isDestructive)
        {
            confirmButton.Background = new SolidColorBrush(Color.Parse("#C42B1C"));
            confirmButton.Foreground = Brushes.White;
        }
        else
        {
            confirmButton.Classes.Add("accent");
        }

        cancelButton.Click += (_, _) => dialog.Close(false);
        confirmButton.Click += (_, _) => dialog.Close(true);

        var buttonsPanel = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            HorizontalAlignment = HorizontalAlignment.Right,
            Spacing = 8,
            Margin = new Thickness(0, 12, 0, 0),
        };
        buttonsPanel.Children.Add(cancelButton);
        buttonsPanel.Children.Add(confirmButton);

        var rootPanel = new StackPanel
        {
            Margin = new Thickness(20, 18, 20, 18),
            Spacing = 10,
        };
        rootPanel.Children.Add(new TextBlock
        {
            Text = title,
            FontSize = 15,
            FontWeight = FontWeight.SemiBold,
            TextWrapping = TextWrapping.Wrap,
        });
        rootPanel.Children.Add(new TextBlock
        {
            Text = message,
            FontSize = 12.5,
            Opacity = 0.88,
            TextWrapping = TextWrapping.Wrap,
            LineHeight = 19,
        });
        rootPanel.Children.Add(buttonsPanel);

        dialog.Content = rootPanel;

        bool? result = await dialog.ShowDialog<bool?>(owner);
        return result == true;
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
