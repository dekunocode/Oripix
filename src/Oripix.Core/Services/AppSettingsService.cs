using System.Text.Json;
using System.Text.Json.Serialization;
using Oripix.Core.Models;

namespace Oripix.Core.Services;

public readonly record struct NormalizedWindowLayout(
    double Width,
    double Height,
    bool Maximized,
    double RightPanelWidth,
    double PreviewSplitRatio);

public static class AppSettingsService
{
    public const double DefaultWindowWidth = 1040.0;
    public const double DefaultWindowHeight = 660.0;
    public const double MinWindowWidth = 820.0;
    public const double MinWindowHeight = 540.0;
    public const double DefaultRightPanelWidth = 340.0;
    public const double MinRightPanelWidth = 300.0;
    public const double MaxRightPanelWidth = 440.0;
    public const double MinLeftWorkspaceWidth = 460.0;
    public const double SplitterWidth = 6.0;
    public const double DefaultPreviewSplitRatio = 1.15;
    public const double MinPreviewSplitRatio = 0.35;
    public const double MaxPreviewSplitRatio = 3.0;

    public static NormalizedWindowLayout NormalizeWindowLayout(
        AppSettings settings,
        double workAreaWidth,
        double workAreaHeight)
    {
        ArgumentNullException.ThrowIfNull(settings);

        double safeWorkW = double.IsFinite(workAreaWidth) && workAreaWidth > 0 ? workAreaWidth : 1920.0;
        double safeWorkH = double.IsFinite(workAreaHeight) && workAreaHeight > 0 ? workAreaHeight : 1080.0;

        double maxW = Math.Max(MinWindowWidth, safeWorkW - 24.0);
        double maxH = Math.Max(MinWindowHeight, safeWorkH - 24.0);

        double rawW = settings.WindowWidth is double ww && double.IsFinite(ww) && ww > 0 ? ww : DefaultWindowWidth;
        double rawH = settings.WindowHeight is double wh && double.IsFinite(wh) && wh > 0 ? wh : DefaultWindowHeight;

        double clampedW = Math.Clamp(rawW, MinWindowWidth, maxW);
        double clampedH = Math.Clamp(rawH, MinWindowHeight, maxH);

        double rawRight = double.IsFinite(settings.RightPanelWidth) && settings.RightPanelWidth > 0
            ? settings.RightPanelWidth
            : DefaultRightPanelWidth;
        double maxAllowedRight = Math.Min(MaxRightPanelWidth, Math.Max(MinRightPanelWidth, clampedW - MinLeftWorkspaceWidth - SplitterWidth));
        double clampedRight = Math.Clamp(rawRight, MinRightPanelWidth, maxAllowedRight);

        double rawRatio = double.IsFinite(settings.PreviewSplitRatio) && settings.PreviewSplitRatio > 0
            ? settings.PreviewSplitRatio
            : DefaultPreviewSplitRatio;
        double clampedRatio = Math.Clamp(rawRatio, MinPreviewSplitRatio, MaxPreviewSplitRatio);

        return new NormalizedWindowLayout(clampedW, clampedH, settings.WindowMaximized, clampedRight, clampedRatio);
    }

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
        Converters = { new PresetKindJsonConverter(), new JsonStringEnumConverter() },
    };

    public static string GetDefaultSettingsPath()
    {
        string? envOverride = Environment.GetEnvironmentVariable("ORIPIX_SETTINGS_PATH");
        if (!string.IsNullOrWhiteSpace(envOverride))
        {
            return envOverride.Trim();
        }

        string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        return Path.Combine(localAppData, "Oripix", "settings.json");
    }

    public static AppSettings Load(string? path = null)
    {
        string targetPath = string.IsNullOrWhiteSpace(path) ? GetDefaultSettingsPath() : path;
        if (!File.Exists(targetPath))
        {
            return new AppSettings();
        }

        try
        {
            string json = File.ReadAllText(targetPath);
            AppSettings? loaded = JsonSerializer.Deserialize<AppSettings>(json, JsonOptions);
            if (loaded is null)
            {
                return new AppSettings();
            }

            if (!HasJsonProperty(json, nameof(AppSettings.SmartEnabled)) && loaded.Preset != PresetKind.Custom)
            {
                CompressionPresetDefinition def = CompressionPresetDefinition.FromKind(loaded.Preset);
                loaded = loaded with
                {
                    SmartEnabled = def.SmartEnabled,
                    TargetSsim2 = def.TargetSsim2,
                    TextGuardIndex = (int)def.TextGuard,
                };
            }

            return loaded;
        }
        catch
        {
            return new AppSettings();
        }
    }

    private static bool HasJsonProperty(string json, string propertyName)
    {
        using var doc = JsonDocument.Parse(json);
        if (doc.RootElement.ValueKind != JsonValueKind.Object)
        {
            return false;
        }

        foreach (JsonProperty prop in doc.RootElement.EnumerateObject())
        {
            if (string.Equals(prop.Name, propertyName, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    private sealed class PresetKindJsonConverter : JsonConverter<PresetKind>
    {
        public override PresetKind Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType == JsonTokenType.String)
            {
                string? raw = reader.GetString()?.Trim();
                if (string.IsNullOrWhiteSpace(raw))
                {
                    return PresetKind.SmartAuto;
                }

                if (Enum.TryParse<PresetKind>(raw, ignoreCase: true, out PresetKind parsed))
                {
                    return parsed;
                }

                return raw.ToLowerInvariant() switch
                {
                    "balanced" => PresetKind.SmartAuto,
                    "weblight" => PresetKind.BlogWeb,
                    "lossless" => PresetKind.PrintScan,
                    "maxzopfli" => PresetKind.MinSize,
                    _ => PresetKind.SmartAuto,
                };
            }

            if (reader.TokenType == JsonTokenType.Number && reader.TryGetInt32(out int num))
            {
                return Enum.IsDefined(typeof(PresetKind), num) ? (PresetKind)num : PresetKind.SmartAuto;
            }

            return PresetKind.SmartAuto;
        }

        public override void Write(Utf8JsonWriter writer, PresetKind value, JsonSerializerOptions options)
        {
            writer.WriteStringValue(value.ToString());
        }
    }

    public static void Save(AppSettings settings, string? path = null)
    {
        ArgumentNullException.ThrowIfNull(settings);

        string targetPath = string.IsNullOrWhiteSpace(path) ? GetDefaultSettingsPath() : path;
        string? dir = Path.GetDirectoryName(targetPath);
        if (!string.IsNullOrEmpty(dir))
        {
            Directory.CreateDirectory(dir);
        }

        string tempPath = $"{targetPath}.{Guid.NewGuid():N}.tmp";
        try
        {
            string json = JsonSerializer.Serialize(settings, JsonOptions);
            File.WriteAllText(tempPath, json);
            File.Move(tempPath, targetPath, overwrite: true);
        }
        catch
        {
            try
            {
                if (File.Exists(tempPath))
                {
                    File.Delete(tempPath);
                }
            }
            catch
            {
                // Best-effort temp cleanup.
            }

            throw;
        }
    }
}
