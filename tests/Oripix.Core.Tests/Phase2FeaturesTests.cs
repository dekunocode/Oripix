using Avalonia.Media.Imaging;
using Oripix.App.Services;
using Oripix.App.ViewModels;
using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

[Collection("Localization")]
public sealed class Phase2FeaturesTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-p2-" + Guid.NewGuid().ToString("N")[..8]);

    public Phase2FeaturesTests()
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
    public void NormalizeWindowLayout_ClampsExtremeAndInvalidValues()
    {
        var extreme = new AppSettings
        {
            WindowWidth = 99999,
            WindowHeight = -200,
            WindowMaximized = true,
            RightPanelWidth = 999,
            PreviewSplitRatio = double.NaN,
        };

        NormalizedWindowLayout layout = AppSettingsService.NormalizeWindowLayout(extreme, 1366, 768);

        Assert.Equal(1366 - 24, layout.Width);
        Assert.Equal(AppSettingsService.DefaultWindowHeight, layout.Height);
        Assert.True(layout.Maximized);
        Assert.Equal(AppSettingsService.MaxRightPanelWidth, layout.RightPanelWidth);
        Assert.Equal(AppSettingsService.DefaultPreviewSplitRatio, layout.PreviewSplitRatio);

        // Narrow screen clamps right panel so left workspace keeps MinLeftWorkspaceWidth
        var narrow = new AppSettings
        {
            WindowWidth = 820,
            WindowHeight = 540,
            RightPanelWidth = 440,
            PreviewSplitRatio = 10.0,
        };
        NormalizedWindowLayout narrowLayout = AppSettingsService.NormalizeWindowLayout(narrow, 900, 600);
        Assert.Equal(820, narrowLayout.Width);
        Assert.Equal(540, narrowLayout.Height);
        Assert.True(narrowLayout.RightPanelWidth <= 820 - AppSettingsService.MinLeftWorkspaceWidth - AppSettingsService.SplitterWidth);
        Assert.Equal(AppSettingsService.MaxPreviewSplitRatio, narrowLayout.PreviewSplitRatio);
    }

    [Fact]
    public void AppSettings_RoundTripsWindowStateAndSplitterRatios()
    {
        string path = Path.Combine(_tempDir, "window-layout.json");
        var original = new AppSettings
        {
            WindowWidth = 1280,
            WindowHeight = 760,
            WindowMaximized = true,
            RightPanelWidth = 380,
            PreviewSplitRatio = 1.65,
        };

        AppSettingsService.Save(original, path);
        AppSettings loaded = AppSettingsService.Load(path);

        Assert.Equal(1280, loaded.WindowWidth);
        Assert.Equal(760, loaded.WindowHeight);
        Assert.True(loaded.WindowMaximized);
        Assert.Equal(380, loaded.RightPanelWidth);
        Assert.Equal(1.65, loaded.PreviewSplitRatio);
    }

    [Fact]
    public void TempFileCleanupService_DeletesOnlyExpiredFiles()
    {
        string dir = Path.Combine(_tempDir, "Clipboard");
        Directory.CreateDirectory(dir);

        string oldFile = Path.Combine(dir, "old.png");
        string freshFile = Path.Combine(dir, "fresh.png");
        File.WriteAllBytes(oldFile, [1, 2, 3]);
        File.WriteAllBytes(freshFile, [4, 5, 6]);

        DateTime now = new(2026, 12, 13, 12, 0, 0, DateTimeKind.Utc);
        File.SetLastWriteTimeUtc(oldFile, now.AddHours(-24));
        File.SetLastWriteTimeUtc(freshFile, now.AddMinutes(-5));

        int deleted = TempFileCleanupService.CleanupDirectory(dir, TimeSpan.FromHours(12), now);

        Assert.Equal(1, deleted);
        Assert.False(File.Exists(oldFile));
        Assert.True(File.Exists(freshFile));

        // Missing directory returns 0 without throwing
        Assert.Equal(0, TempFileCleanupService.CleanupDirectory(Path.Combine(_tempDir, "missing"), TimeSpan.FromHours(1), now));
    }

    [Fact]
    public void LocalizedErrors_TranslateAcrossAllSixLanguagesAndUpdateQueueItemLive()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            string dummyPath = Path.Combine(_tempDir, "broken.png");
            File.WriteAllBytes(dummyPath, [0x00, 0x01, 0x02]);
            var item = new QueueItemViewModel(new DiscoveredImage(dummyPath, null, 3));
            item.ApplyResult(new BatchItemResult
            {
                SourcePath = dummyPath,
                Status = NativeStatusCode.ErrUnsupportedFormat,
                OriginalBytes = 3,
                OutputBytes = 3,
                ErrorMessage = "Unsupported image",
            });

            var seenMessages = new HashSet<string>(StringComparer.Ordinal);
            foreach (AppLanguage lang in AppStrings.SupportedLanguages)
            {
                AppStrings.Current.SetLanguage(lang);
                item.RefreshLocalization();

                Assert.False(string.IsNullOrWhiteSpace(item.ErrorMessage));
                seenMessages.Add(item.ErrorMessage!);

                string cancelled = FormattingHelper.FormatErrorMessage(NativeStatusCode.ErrCancelled, "error.cancelled", "Cancelled.");
                Assert.Equal(AppStrings.Current.Get("error.cancelled"), cancelled);
            }

            Assert.Equal(AppStrings.SupportedLanguages.Count, seenMessages.Count);
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }

    [Fact]
    public async Task StartCompression_SkipsCompletedItems_WhileRecompressAllProcessesEverything()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            AppStrings.Current.SetLanguage(AppLanguage.English);
            string img1 = Path.Combine(_tempDir, "img1.png");
            string img2 = Path.Combine(_tempDir, "img2.png");
            File.WriteAllBytes(img1, TestPngBuilder.CreateRgbaTexturedPng(64, 64));
            File.WriteAllBytes(img2, TestPngBuilder.CreateRgbaTexturedPng(64, 64));

            string settingsPath = Path.Combine(_tempDir, "settings.json");
            var fakePlatform = new FakePlatformInteractionService();
            using var vm = new MainWindowViewModel(
                platform: fakePlatform,
                dispatchToUi: a => a(),
                settingsPath: settingsPath);
            vm.IsPreviewOpen = false;
            vm.SmartEnabled = false;
            vm.LossyEnabled = true;

            vm.AddPaths([img1]);
            Assert.False(vm.ClearCompletedCommand.CanExecute(null));

            // First F5 compresses img1
            await vm.StartCompressionCommand.ExecuteAsync(null);
            Assert.True(vm.Items[0].IsCompleted);
            Assert.True(vm.ClearCompletedCommand.CanExecute(null));

            // Pressing F5 again with all items completed skips and shows localized notice
            string out1 = vm.Items[0].OutputPath!;
            DateTime firstOutWrite = File.GetLastWriteTimeUtc(out1);
            await vm.StartCompressionCommand.ExecuteAsync(null);
            Assert.Equal(AppStrings.Current.Get("status.all_already_compressed"), vm.StatusMessage);
            Assert.Equal(firstOutWrite, File.GetLastWriteTimeUtc(out1));

            // Add img2 and press F5: only img2 should be processed
            vm.AddPaths([img2]);
            await vm.StartCompressionCommand.ExecuteAsync(null);
            Assert.True(vm.Items[1].IsCompleted);
            Assert.Contains("1 / 1", vm.StatusMessage);

            // RecompressAll processes both items (2 / 2)
            await vm.RecompressAllCommand.ExecuteAsync(null);
            Assert.Contains("2 / 2", vm.StatusMessage);

            // ClearCompleted removes both and disables CanExecute
            vm.ClearCompletedCommand.Execute(null);
            Assert.Empty(vm.Items);
            Assert.False(vm.ClearCompletedCommand.CanExecute(null));
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }

    [Fact]
    public async Task SafetyGuards_ConfirmOverwriteWithoutRecycleBinAndLargeClearAll()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            AppStrings.Current.SetLanguage(AppLanguage.English);
            var files = new List<string>();
            byte[] samplePng = TestPngBuilder.CreateRgbaTexturedPng(32, 32);
            for (int i = 0; i < 10; i++)
            {
                string p = Path.Combine(_tempDir, $"sample_{i:D2}.png");
                File.WriteAllBytes(p, samplePng);
                files.Add(p);
            }

            string settingsPath = Path.Combine(_tempDir, "guard-settings.json");
            var fakePlatform = new FakePlatformInteractionService { NextConfirmResult = false };
            using var vm = new MainWindowViewModel(
                platform: fakePlatform,
                dispatchToUi: a => a(),
                settingsPath: settingsPath);
            vm.IsPreviewOpen = false;
            vm.SelectedOutputModeIndex = (int)OutputMode.OverwriteOriginal;
            vm.BackupToRecycleBin = false;
            vm.AddPaths(files);

            // Overwrite without Recycle Bin asks confirmation; declining aborts batch
            await vm.StartCompressionCommand.ExecuteAsync(null);
            Assert.Equal(1, fakePlatform.ConfirmCallCount);
            Assert.All(vm.Items, item => Assert.Equal(QueueItemStatus.Pending, item.Status));

            // ClearAll with 10 items asks confirmation; declining preserves queue
            await vm.ClearAllCommand.ExecuteAsync(null);
            Assert.Equal(2, fakePlatform.ConfirmCallCount);
            Assert.Equal(10, vm.Items.Count);

            // Confirming clears queue
            fakePlatform.NextConfirmResult = true;
            await vm.ClearAllCommand.ExecuteAsync(null);
            Assert.Equal(3, fakePlatform.ConfirmCallCount);
            Assert.Empty(vm.Items);
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }

    private sealed class FakePlatformInteractionService : IPlatformInteractionService
    {
        public bool NextConfirmResult { get; set; } = true;
        public int ConfirmCallCount { get; private set; }
        public string? LastCopiedText { get; private set; }

        public Task<IReadOnlyList<string>> PickImageFilesAsync() => Task.FromResult<IReadOnlyList<string>>([]);
        public Task<IReadOnlyList<string>> PickFoldersAsync() => Task.FromResult<IReadOnlyList<string>>([]);
        public Task<string?> PickSingleFolderAsync(string title) => Task.FromResult<string?>(null);
        public Task<IReadOnlyList<string>> PasteFromClipboardAsync() => Task.FromResult<IReadOnlyList<string>>([]);
        public Task<bool> CopyImageToClipboardAsync(Bitmap bitmap, string? filePath = null) => Task.FromResult(true);

        public Task<bool> CopyTextToClipboardAsync(string text)
        {
            LastCopiedText = text;
            return Task.FromResult(true);
        }

        public void OpenFolderInExplorer(string fileOrFolderPath)
        {
        }

        public Task<bool> ConfirmAsync(string title, string message, string confirmText, string cancelText, bool isDestructive = false)
        {
            ConfirmCallCount++;
            return Task.FromResult(NextConfirmResult);
        }

        public Task ShowUpdateDialogAsync(
            string currentVersion,
            UpdateReleaseInfo release,
            Func<bool> isBusyChecker,
            Func<IProgress<UpdateProgress>, CancellationToken, Task<UpdateApplyResult>> applyUpdateAsync,
            Action<string?> openOfficialPage,
            Action requestShutdown) => Task.CompletedTask;

        public void ShutdownApplication()
        {
        }
    }
}
