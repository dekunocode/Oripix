using System.Diagnostics;
using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;
using Avalonia.Threading;
using Oripix.Core.Localization;
using Oripix.Core.Services;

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

    public async Task ShowUpdateDialogAsync(
        string currentVersion,
        UpdateReleaseInfo release,
        Func<bool> isBusyChecker,
        Func<IProgress<UpdateProgress>, CancellationToken, Task<UpdateApplyResult>> applyUpdateAsync,
        Action<string?> openOfficialPage,
        Action requestShutdown)
    {
        AppStrings loc = AppStrings.Current;
        using var cts = new CancellationTokenSource();
        bool isApplying = false;
        bool isCriticalPhase = false;

        var dialog = new Window
        {
            Title = loc.Get("update.dialog_title"),
            Width = 470,
            SizeToContent = SizeToContent.Height,
            CanResize = false,
            ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.CenterOwner,
            FontFamily = owner.FontFamily,
            Icon = owner.Icon,
        };

        var versionText = new TextBlock
        {
            Text = loc.Format("update.dialog_version_line", currentVersion, release.Version),
            FontSize = 13,
            FontWeight = FontWeight.SemiBold,
            TextWrapping = TextWrapping.Wrap,
        };

        var descText = new TextBlock
        {
            Text = loc.Get("update.dialog_description"),
            FontSize = 12,
            Opacity = 0.85,
            TextWrapping = TextWrapping.Wrap,
            LineHeight = 18,
        };

        bool initiallyBusy = isBusyChecker();
        var busyWarning = new Border
        {
            IsVisible = initiallyBusy,
            Padding = new Thickness(10, 7),
            CornerRadius = new CornerRadius(6),
            BorderThickness = new Thickness(1),
            BorderBrush = new SolidColorBrush(Color.Parse("#CA5010"), 0.55),
            Background = new SolidColorBrush(Color.Parse("#CA5010"), 0.14),
            Child = new TextBlock
            {
                Text = loc.Get("update.dialog_busy_guard"),
                FontSize = 12,
                TextWrapping = TextWrapping.Wrap,
                LineHeight = 17,
            },
        };

        var progressBar = new ProgressBar
        {
            Minimum = 0,
            Maximum = 100,
            Value = 0,
            Height = 6,
            IsVisible = false,
        };

        var statusText = new TextBlock
        {
            FontSize = 12,
            Opacity = 0.9,
            TextWrapping = TextWrapping.Wrap,
            LineHeight = 18,
            IsVisible = false,
        };

        var laterButton = new Button
        {
            Content = loc.Get("update.dialog_btn_later"),
            Padding = new Thickness(12, 6),
            MinWidth = 76,
            HorizontalContentAlignment = HorizontalAlignment.Center,
            IsCancel = true,
        };
        AutomationProperties.SetName(laterButton, loc.Get("update.dialog_btn_later"));

        var officialButton = new Button
        {
            Content = loc.Get("update.dialog_btn_official"),
            Padding = new Thickness(12, 6),
            HorizontalContentAlignment = HorizontalAlignment.Center,
        };
        AutomationProperties.SetName(officialButton, loc.Get("update.dialog_btn_official"));

        var updateButton = new Button
        {
            Content = loc.Get("update.dialog_btn_update"),
            Padding = new Thickness(14, 6),
            FontWeight = FontWeight.SemiBold,
            HorizontalContentAlignment = HorizontalAlignment.Center,
            IsDefault = !initiallyBusy,
            IsEnabled = !initiallyBusy,
        };
        updateButton.Classes.Add("accent");
        AutomationProperties.SetName(updateButton, loc.Get("update.dialog_btn_update"));

        laterButton.Click += (_, _) =>
        {
            if (isCriticalPhase)
            {
                return;
            }

            if (isApplying)
            {
                try { cts.Cancel(); } catch (ObjectDisposedException) { }
            }

            dialog.Close();
        };

        officialButton.Click += (_, _) =>
        {
            openOfficialPage(AppUpdater.FallbackUrl);
        };

        updateButton.Click += async (_, _) =>
        {
            if (isApplying)
            {
                return;
            }

            if (isBusyChecker())
            {
                busyWarning.IsVisible = true;
                updateButton.IsEnabled = false;
                return;
            }

            busyWarning.IsVisible = false;
            isApplying = true;
            updateButton.IsEnabled = false;
            progressBar.IsVisible = true;
            progressBar.IsIndeterminate = true;
            statusText.IsVisible = true;
            statusText.Foreground = null;
            statusText.Text = loc.Get("update.stage_preparing");

            var progress = new Progress<UpdateProgress>(p =>
            {
                Dispatcher.UIThread.Post(() =>
                {
                    switch (p.Stage)
                    {
                        case UpdateStage.Preparing:
                            progressBar.IsIndeterminate = true;
                            statusText.Text = loc.Get("update.stage_preparing");
                            break;
                        case UpdateStage.DownloadingChecksum:
                            progressBar.IsIndeterminate = true;
                            statusText.Text = loc.Get("update.stage_checksum");
                            break;
                        case UpdateStage.DownloadingPackage:
                            if (p.Percent is double pct)
                            {
                                progressBar.IsIndeterminate = false;
                                progressBar.Value = pct;
                                statusText.Text = loc.Format("update.stage_downloading", pct);
                            }
                            else
                            {
                                progressBar.IsIndeterminate = true;
                                statusText.Text = loc.Format("update.stage_downloading_bytes", FormattingHelper.FormatBytes(p.BytesReceived));
                            }

                            break;
                        case UpdateStage.VerifyingChecksum:
                            progressBar.IsIndeterminate = true;
                            statusText.Text = loc.Get("update.stage_verifying");
                            break;
                        case UpdateStage.ReplacingExecutable:
                            isCriticalPhase = true;
                            laterButton.IsEnabled = false;
                            progressBar.IsIndeterminate = true;
                            statusText.Text = loc.Get("update.stage_replacing");
                            break;
                        case UpdateStage.Launching:
                            isCriticalPhase = true;
                            laterButton.IsEnabled = false;
                            progressBar.IsIndeterminate = true;
                            statusText.Text = loc.Get("update.stage_launching");
                            break;
                    }
                });
            });

            UpdateApplyResult result;
            try
            {
                result = await applyUpdateAsync(progress, cts.Token);
            }
            catch (Exception ex)
            {
                result = new UpdateApplyResult(UpdateApplyOutcome.DownloadFailed, AppUpdater.FallbackUrl, ex.Message);
            }

            isApplying = false;
            isCriticalPhase = false;
            laterButton.IsEnabled = true;

            if (result.IsSuccess)
            {
                dialog.Close();
                requestShutdown();
                return;
            }

            progressBar.IsVisible = false;
            progressBar.IsIndeterminate = false;

            if (result.Outcome == UpdateApplyOutcome.GuardedWhileBusy)
            {
                busyWarning.IsVisible = true;
                statusText.IsVisible = false;
                updateButton.IsEnabled = false;
                return;
            }

            if (result.Outcome == UpdateApplyOutcome.Cancelled)
            {
                statusText.IsVisible = false;
                updateButton.IsEnabled = !isBusyChecker();
                return;
            }

            statusText.IsVisible = true;
            statusText.Foreground = new SolidColorBrush(Color.Parse("#C42B1C"));
            statusText.Text = result.Outcome switch
            {
                UpdateApplyOutcome.PermissionDenied => loc.Get("update.err_permission"),
                UpdateApplyOutcome.ChecksumMissing => loc.Get("update.err_checksum_missing"),
                UpdateApplyOutcome.ChecksumMismatch => loc.Get("update.err_checksum_mismatch"),
                _ => loc.Get("update.err_failed"),
            };
            updateButton.IsEnabled = !isBusyChecker();
        };

        dialog.Closing += (_, e) =>
        {
            if (isCriticalPhase)
            {
                e.Cancel = true;
                return;
            }

            if (isApplying)
            {
                try { cts.Cancel(); } catch (ObjectDisposedException) { }
            }
        };

        var buttonsPanel = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            HorizontalAlignment = HorizontalAlignment.Right,
            Spacing = 8,
            Margin = new Thickness(0, 10, 0, 0),
        };
        buttonsPanel.Children.Add(laterButton);
        buttonsPanel.Children.Add(officialButton);
        buttonsPanel.Children.Add(updateButton);

        var rootPanel = new StackPanel
        {
            Margin = new Thickness(20, 18, 20, 18),
            Spacing = 10,
        };
        rootPanel.Children.Add(new TextBlock
        {
            Text = loc.Get("update.dialog_title"),
            FontSize = 15,
            FontWeight = FontWeight.SemiBold,
            TextWrapping = TextWrapping.Wrap,
        });
        rootPanel.Children.Add(versionText);
        rootPanel.Children.Add(descText);
        rootPanel.Children.Add(busyWarning);
        rootPanel.Children.Add(progressBar);
        rootPanel.Children.Add(statusText);
        rootPanel.Children.Add(buttonsPanel);

        dialog.Content = rootPanel;
        await dialog.ShowDialog(owner);
    }

    public void ShutdownApplication()
    {
        if (Application.Current?.ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.Shutdown();
        }
        else
        {
            owner.Close();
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
