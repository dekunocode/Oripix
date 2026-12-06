using System.Text.Json;
using System.Text.Json.Serialization;
using Oripix.Core.Models;

namespace Oripix.Core.Services;

public static class AppSettingsService
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
        Converters = { new PresetKindJsonConverter(), new JsonStringEnumConverter() },
    };

    public static string GetDefaultSettingsPath()
    {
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
