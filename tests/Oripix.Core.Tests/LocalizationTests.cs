using System.Globalization;
using System.Text.RegularExpressions;
using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

[Collection("Localization")]
public sealed partial class LocalizationTests
{
    [GeneratedRegex(@"\{(\d+)(?:[:][^}]*)?\}")]
    private static partial Regex PlaceholderRegex();

    [Fact]
    public void AllSupportedLanguages_HaveExactSameKeySetAndNonEmptyValues()
    {
        IReadOnlyDictionary<string, string> enMap = AppStrings.GetResourceMap(AppLanguage.English);
        Assert.NotEmpty(enMap);

        foreach (AppLanguage lang in AppStrings.SupportedLanguages)
        {
            IReadOnlyDictionary<string, string> map = AppStrings.GetResourceMap(lang);

            var missing = enMap.Keys.Except(map.Keys, StringComparer.Ordinal).OrderBy(k => k).ToList();
            var extra = map.Keys.Except(enMap.Keys, StringComparer.Ordinal).OrderBy(k => k).ToList();

            Assert.True(missing.Count == 0, $"{lang} is missing keys: {string.Join(", ", missing)}");
            Assert.True(extra.Count == 0, $"{lang} has unexpected extra keys: {string.Join(", ", extra)}");

            foreach ((string key, string value) in map)
            {
                Assert.False(string.IsNullOrWhiteSpace(value), $"{lang} has empty value for key '{key}'.");
            }
        }
    }

    [Fact]
    public void AllSupportedLanguages_HaveMatchingFormatPlaceholders()
    {
        IReadOnlyDictionary<string, string> enMap = AppStrings.GetResourceMap(AppLanguage.English);

        foreach (AppLanguage lang in AppStrings.SupportedLanguages)
        {
            IReadOnlyDictionary<string, string> map = AppStrings.GetResourceMap(lang);

            foreach ((string key, string enVal) in enMap)
            {
                string localizedVal = map[key];
                var enPlaceholders = ExtractPlaceholderIndices(enVal);
                var locPlaceholders = ExtractPlaceholderIndices(localizedVal);

                Assert.True(
                    enPlaceholders.SetEquals(locPlaceholders),
                    $"Placeholder mismatch in {lang} for key '{key}': en=[{string.Join(",", enPlaceholders)}], {lang}=[{string.Join(",", locPlaceholders)}]");

                // Verify string.Format succeeds with dummy numeric args.
                if (enPlaceholders.Count > 0)
                {
                    int maxIdx = enPlaceholders.Max();
                    object[] args = Enumerable.Range(0, maxIdx + 1).Select(i => (object)(i + 1.5)).ToArray();
                    string formatted = string.Format(CultureInfo.InvariantCulture, localizedVal, args);
                    Assert.False(string.IsNullOrWhiteSpace(formatted));
                }
            }
        }
    }

    [Theory]
    [InlineData("ja-JP", AppLanguage.Japanese)]
    [InlineData("ja", AppLanguage.Japanese)]
    [InlineData("zh-CN", AppLanguage.ChineseSimplified)]
    [InlineData("zh-SG", AppLanguage.ChineseSimplified)]
    [InlineData("zh-Hans", AppLanguage.ChineseSimplified)]
    [InlineData("zh-Hans-CN", AppLanguage.ChineseSimplified)]
    [InlineData("zh-TW", AppLanguage.ChineseTraditional)]
    [InlineData("zh-HK", AppLanguage.ChineseTraditional)]
    [InlineData("zh-MO", AppLanguage.ChineseTraditional)]
    [InlineData("zh-Hant", AppLanguage.ChineseTraditional)]
    [InlineData("zh-Hant-TW", AppLanguage.ChineseTraditional)]
    [InlineData("th-TH", AppLanguage.Thai)]
    [InlineData("th", AppLanguage.Thai)]
    [InlineData("es-ES", AppLanguage.Spanish)]
    [InlineData("es-MX", AppLanguage.Spanish)]
    [InlineData("es-419", AppLanguage.Spanish)]
    [InlineData("es", AppLanguage.Spanish)]
    [InlineData("en-US", AppLanguage.English)]
    [InlineData("fr-FR", AppLanguage.English)]
    [InlineData("de-DE", AppLanguage.English)]
    public void AutoLanguageResolution_MapsUiCultureToExpectedLanguage(string cultureName, AppLanguage expected)
    {
        CultureInfo culture = CultureInfo.GetCultureInfo(cultureName);
        AppLanguage resolved = AppStrings.ResolveLanguage(AppLanguage.Auto, culture);
        Assert.Equal(expected, resolved);
    }

    [Fact]
    public void LiveLanguageSwitch_UpdatesAllSupportedLanguagesPresetsFormattingAndFonts()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        int eventCount = 0;
        void OnChanged(object? s, EventArgs e) => eventCount++;

        AppStrings.Current.LanguageChanged += OnChanged;
        try
        {
            var seenWindowTitles = new HashSet<string>(StringComparer.Ordinal);
            var seenSmartAutoNames = new HashSet<string>(StringComparer.Ordinal);

            foreach (AppLanguage lang in AppStrings.SupportedLanguages)
            {
                AppStrings.Current.SetLanguage(lang);

                Assert.Equal(lang, AppStrings.Current.ResolvedLanguage);
                Assert.Equal(AppStrings.GetCulture(lang).Name, AppStrings.Current.ResolvedCulture.Name);
                Assert.False(string.IsNullOrWhiteSpace(AppStrings.Current.FontFamilyName));

                seenWindowTitles.Add(AppStrings.Current.WindowTitle);
                seenSmartAutoNames.Add(CompressionPresetDefinition.SmartAuto.DisplayName);

                foreach (CompressionPresetDefinition preset in CompressionPresetDefinition.All)
                {
                    Assert.False(string.IsNullOrWhiteSpace(preset.DisplayName));
                    Assert.False(string.IsNullOrWhiteSpace(preset.ShortBadge));
                    Assert.False(string.IsNullOrWhiteSpace(preset.Description));
                }

                string quality = FormattingHelper.FormatPerceptualQualityLabel(84.5f);
                Assert.Contains("84.5", quality);

                string fullDecision = FormattingHelper.FormatDecisionSummary(
                    NativeImageFormat.Png,
                    null,
                    128,
                    128,
                    NativeDecisionFlags.SmartUsed | NativeDecisionFlags.TextGuardApplied,
                    includePrefix: true);
                string bodyOnly = FormattingHelper.FormatDecisionSummary(
                    NativeImageFormat.Png,
                    null,
                    128,
                    128,
                    NativeDecisionFlags.SmartUsed | NativeDecisionFlags.TextGuardApplied,
                    includePrefix: false);

                Assert.Contains(bodyOnly, fullDecision);
                Assert.NotEqual(bodyOnly, fullDecision);

                string queueTag = FormattingHelper.FormatQueueDecisionTag(
                    NativeImageFormat.WebP,
                    78f,
                    0,
                    NativeDecisionFlags.SmartUsed | NativeDecisionFlags.FormatAutoSelected,
                    82.1f);
                Assert.Contains("WebP Q78", queueTag);
            }

            Assert.Equal(AppStrings.SupportedLanguages.Count, eventCount);
            Assert.Equal(AppStrings.SupportedLanguages.Count, seenWindowTitles.Count);
            Assert.Equal(AppStrings.SupportedLanguages.Count, seenSmartAutoNames.Count);

            // Verify language-specific font priorities
            Assert.Contains("Microsoft YaHei UI", AppStrings.GetFontFamilyName(AppLanguage.ChineseSimplified));
            Assert.Contains("Microsoft JhengHei UI", AppStrings.GetFontFamilyName(AppLanguage.ChineseTraditional));
            Assert.Contains("Leelawadee UI", AppStrings.GetFontFamilyName(AppLanguage.Thai));
            Assert.Contains("Yu Gothic UI", AppStrings.GetFontFamilyName(AppLanguage.Japanese));
        }
        finally
        {
            AppStrings.Current.LanguageChanged -= OnChanged;
            AppStrings.Current.SetLanguage(prev);
        }
    }

    [Fact]
    public void BuildLanguageOptions_ContainsAutoAndAllSixEndonyms()
    {
        AppLanguage prev = AppStrings.Current.Preference;
        try
        {
            AppStrings.Current.SetLanguage(AppLanguage.English);
            IReadOnlyList<LanguageOption> options = AppStrings.Current.BuildLanguageOptions();

            Assert.Equal(7, options.Count);
            Assert.Equal(AppLanguage.Auto, options[0].Language);
            Assert.Contains(options, o => o.Language == AppLanguage.Japanese && o.Label == "日本語");
            Assert.Contains(options, o => o.Language == AppLanguage.English && o.Label == "English");
            Assert.Contains(options, o => o.Language == AppLanguage.ChineseSimplified && o.Label == "简体中文");
            Assert.Contains(options, o => o.Language == AppLanguage.ChineseTraditional && o.Label == "繁體中文");
            Assert.Contains(options, o => o.Language == AppLanguage.Thai && o.Label == "ไทย");
            Assert.Contains(options, o => o.Language == AppLanguage.Spanish && o.Label == "Español");
        }
        finally
        {
            AppStrings.Current.SetLanguage(prev);
        }
    }

    [Theory]
    [InlineData(AppLanguage.ChineseSimplified)]
    [InlineData(AppLanguage.ChineseTraditional)]
    [InlineData(AppLanguage.Thai)]
    [InlineData(AppLanguage.Spanish)]
    public void AppSettings_RoundTripsNewLanguages(AppLanguage lang)
    {
        string tempDir = Path.Combine(Path.GetTempPath(), "oripix-lang-test-" + Guid.NewGuid().ToString("N")[..8]);
        Directory.CreateDirectory(tempDir);
        try
        {
            string path = Path.Combine(tempDir, "settings.json");
            var original = new AppSettings { Language = lang };
            AppSettingsService.Save(original, path);
            AppSettings loaded = AppSettingsService.Load(path);
            Assert.Equal(lang, loaded.Language);
        }
        finally
        {
            if (Directory.Exists(tempDir))
            {
                Directory.Delete(tempDir, recursive: true);
            }
        }
    }

    private static HashSet<int> ExtractPlaceholderIndices(string template)
    {
        var set = new HashSet<int>();
        foreach (Match m in PlaceholderRegex().Matches(template))
        {
            set.Add(int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture));
        }

        return set;
    }
}
