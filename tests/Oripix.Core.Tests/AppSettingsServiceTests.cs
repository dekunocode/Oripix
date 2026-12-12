using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

[Collection("Localization")]
public sealed class AppSettingsServiceTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-settings-" + Guid.NewGuid().ToString("N")[..8]);

    public AppSettingsServiceTests()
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
    public void Load_WhenMissing_ReturnsDefaultSettings()
    {
        string path = Path.Combine(_tempDir, "missing.json");
        AppSettings loaded = AppSettingsService.Load(path);

        Assert.Equal(PresetKind.SmartAuto, loaded.Preset);
        Assert.Equal(AppLanguage.Auto, loaded.Language);
        Assert.True(loaded.SmartEnabled);
        Assert.Equal(83.0, loaded.TargetSsim2);
        Assert.False(loaded.IsAdvancedMode);
        Assert.Equal(256, loaded.MaxColors);
        Assert.True(loaded.IsPreviewOpen);
    }

    [Fact]
    public void SaveAndLoad_RoundTripsAllProperties()
    {
        string path = Path.Combine(_tempDir, "nested", "settings.json");
        var original = new AppSettings
        {
            Preset = PresetKind.Custom,
            Language = AppLanguage.English,
            SmartEnabled = false,
            TargetSsim2 = 88.0,
            TextGuardIndex = 1,
            IsAdvancedMode = true,
            LossyEnabled = false,
            MaxColors = 64,
            DitheringPercent = 45,
            OptimizationLevel = 5,
            ZopfliEnabled = true,
            MetadataPolicyIndex = 2,
            KeepOriginalIfLarger = false,
            PreserveTimestamps = false,
            OutputModeIndex = 1,
            OutputSuffix = "_tiny",
            OutputDirectory = @"C:\Out\Images",
            PreserveFolderStructure = false,
            BackupToRecycleBin = false,
            ParallelismDegree = 4,
            IsPreviewOpen = false,
            PreviewViewModeIndex = 2,
            PreviewBackdropIndex = 3,
        };

        AppSettingsService.Save(original, path);
        AppSettings loaded = AppSettingsService.Load(path);

        Assert.Equal(original, loaded);
    }

    [Theory]
    [InlineData("Balanced", PresetKind.SmartAuto, true, 83.0)]
    [InlineData("WebLight", PresetKind.BlogWeb, true, 76.0)]
    [InlineData("Lossless", PresetKind.PrintScan, false, 100.0)]
    [InlineData("MaxZopfli", PresetKind.MinSize, true, 74.0)]
    public void Load_LegacyPresetJson_MigratesToScenarioPresetAndSmartDefaults(
        string legacyName,
        PresetKind expectedPreset,
        bool expectedSmartEnabled,
        double expectedTargetSsim2)
    {
        string path = Path.Combine(_tempDir, $"legacy-{legacyName}.json");
        string legacyJson = $$"""
        {
          "Preset": "{{legacyName}}",
          "LossyEnabled": true,
          "MaxColors": 256,
          "OutputSuffix": "_old"
        }
        """;
        File.WriteAllText(path, legacyJson);

        AppSettings loaded = AppSettingsService.Load(path);

        Assert.Equal(expectedPreset, loaded.Preset);
        Assert.Equal(expectedSmartEnabled, loaded.SmartEnabled);
        Assert.Equal(expectedTargetSsim2, loaded.TargetSsim2);
        Assert.Equal("_old", loaded.OutputSuffix);
    }

    [Fact]
    public void Load_WhenCorruptJson_FallsBackToDefaults()
    {
        string path = Path.Combine(_tempDir, "corrupt.json");
        File.WriteAllText(path, "{ this is not valid json");

        AppSettings loaded = AppSettingsService.Load(path);
        Assert.Equal(new AppSettings(), loaded);
    }

    [Fact]
    public void FormattingHelper_FormatsPerceptualLabelsAndDecisionSummaries()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            AppStrings.Current.SetLanguage(AppLanguage.Japanese);

            Assert.Equal("完全可逆 (100)", FormattingHelper.FormatPerceptualQualityLabel(100.0f));
            Assert.Equal("視覚品質 89.2 (ほぼ無劣化)", FormattingHelper.FormatPerceptualQualityLabel(89.2f));
            Assert.Equal("視覚品質 83.5 (高画質)", FormattingHelper.FormatPerceptualQualityLabel(83.5f));
            Assert.Equal("視覚品質 75.0 (標準)", FormattingHelper.FormatPerceptualQualityLabel(75.0f));

            string jpegSummary = FormattingHelper.FormatDecisionSummary(
                NativeImageFormat.Jpeg,
                78f,
                0,
                0,
                NativeDecisionFlags.SmartUsed | NativeDecisionFlags.TextGuardApplied);
            Assert.Equal("自動: JPEG Q78 (文字保護 4:4:4)", jpegSummary);

            string pngFallback = FormattingHelper.FormatDecisionSummary(
                NativeImageFormat.Png,
                null,
                0,
                0,
                NativeDecisionFlags.SmartUsed | NativeDecisionFlags.PngFallbackLosslessQuality | NativeDecisionFlags.FastPreviewEstimate);
            Assert.Equal("推定: PNG 可逆保護 (画質維持)", pngFallback);

            string queueTag = FormattingHelper.FormatQueueDecisionTag(
                NativeImageFormat.Png,
                null,
                64,
                NativeDecisionFlags.SmartUsed,
                84.3f);
            Assert.Equal("64色 · 品質84", queueTag);

            string autoFmtSummary = FormattingHelper.FormatDecisionSummary(
                NativeImageFormat.WebP,
                74f,
                0,
                0,
                NativeDecisionFlags.SmartUsed | NativeDecisionFlags.FormatAutoSelected);
            Assert.Equal("最適形式: WebP Q74", autoFmtSummary);

            string autoFmtQueueTag = FormattingHelper.FormatQueueDecisionTag(
                NativeImageFormat.WebP,
                74f,
                0,
                NativeDecisionFlags.SmartUsed | NativeDecisionFlags.FormatAutoSelected,
                76.4f);
            Assert.Equal("→WebP Q74 · 品質76", autoFmtQueueTag);
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }

    [Fact]
    public void Localization_SwitchesPresetsAndFormattingBetweenJapaneseAndEnglish()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            AppStrings.Current.SetLanguage(AppLanguage.English);
            Assert.True(AppStrings.Current.IsEnglish);
            Assert.Equal("Smart Auto", CompressionPresetDefinition.SmartAuto.DisplayName);
            Assert.Equal("Auto Perceptual", CompressionPresetDefinition.SmartAuto.ShortBadge);
            Assert.Equal("Lossless (100)", FormattingHelper.FormatPerceptualQualityLabel(100.0f));
            Assert.Equal("Quality 89.2 (Near Lossless)", FormattingHelper.FormatPerceptualQualityLabel(89.2f));
            Assert.Equal(
                "Best Format: WebP Q74",
                FormattingHelper.FormatDecisionSummary(
                    NativeImageFormat.WebP,
                    74f,
                    0,
                    0,
                    NativeDecisionFlags.SmartUsed | NativeDecisionFlags.FormatAutoSelected));

            AppStrings.Current.SetLanguage(AppLanguage.Japanese);
            Assert.False(AppStrings.Current.IsEnglish);
            Assert.Equal("おまかせ自動", CompressionPresetDefinition.SmartAuto.DisplayName);
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }
}
