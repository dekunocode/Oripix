using Oripix.Core.Interop;
using Oripix.Core.Localization;

namespace Oripix.Core.Services;

public static class FormattingHelper
{
    public static string FormatBytes(long bytes)
    {
        if (bytes < 0)
        {
            return "0 B";
        }

        string[] units = ["B", "KB", "MB", "GB"];
        double value = bytes;
        int unitIndex = 0;

        while (value >= 1024.0 && unitIndex < units.Length - 1)
        {
            value /= 1024.0;
            unitIndex++;
        }

        return unitIndex == 0
            ? $"{bytes:N0} B"
            : $"{value:0.##} {units[unitIndex]}";
    }

    public static string FormatSavingsPercent(long originalBytes, long outputBytes)
    {
        if (originalBytes <= 0)
        {
            return "0.0%";
        }

        double ratio = (double)(originalBytes - outputBytes) / originalBytes * 100.0;
        return ratio >= 0
            ? $"-{ratio:0.0}%"
            : $"+{Math.Abs(ratio):0.0}%";
    }

    public static string FormatPerceptualQualityLabel(float ssim2)
    {
        AppStrings loc = AppStrings.Current;
        if (ssim2 >= 99.9f)
        {
            return loc.T("完全可逆 (100)", "Lossless (100)");
        }

        string tier = ssim2 switch
        {
            >= 88.0f => loc.T("ほぼ無劣化", "Near Lossless"),
            >= 80.0f => loc.T("高画質", "High Quality"),
            >= 72.0f => loc.T("標準", "Balanced"),
            _ => loc.T("軽量", "Compact"),
        };
        return loc.IsEnglish
            ? $"Quality {ssim2:0.0} ({tier})"
            : $"視覚品質 {ssim2:0.0} ({tier})";
    }

    public static string FormatDecisionSummary(
        NativeImageFormat fmt,
        float? selectedQuality,
        ushort selectedColors,
        ushort paletteColors,
        NativeDecisionFlags flags)
    {
        if (!flags.HasFlag(NativeDecisionFlags.SmartUsed))
        {
            return string.Empty;
        }

        AppStrings loc = AppStrings.Current;
        string prefix = flags.HasFlag(NativeDecisionFlags.FormatAutoSelected)
            ? loc.T("最適形式", "Best Format")
            : flags.HasFlag(NativeDecisionFlags.FastPreviewEstimate)
                ? loc.T("推定", "Est.")
                : loc.T("自動", "Auto");

        if (fmt == NativeImageFormat.Png)
        {
            if (flags.HasFlag(NativeDecisionFlags.PngLowColorsLossless))
            {
                return loc.T($"{prefix}: PNG 可逆 (256色以下)", $"{prefix}: PNG Lossless (<=256 colors)");
            }

            if (flags.HasFlag(NativeDecisionFlags.PngFallbackLosslessQuality))
            {
                return loc.T($"{prefix}: PNG 可逆保護 (画質維持)", $"{prefix}: PNG Lossless Guard");
            }

            ushort colors = selectedColors > 0 ? selectedColors : paletteColors;
            if (colors > 0)
            {
                return flags.HasFlag(NativeDecisionFlags.TextGuardApplied)
                    ? loc.T($"{prefix}: PNG {colors}色 (文字保護)", $"{prefix}: PNG {colors} colors (Text Guard)")
                    : loc.T($"{prefix}: PNG {colors}色", $"{prefix}: PNG {colors} colors");
            }

            return loc.T($"{prefix}: PNG 可逆", $"{prefix}: PNG Lossless");
        }

        if (fmt == NativeImageFormat.WebP)
        {
            if (flags.HasFlag(NativeDecisionFlags.WebPChoseLossless))
            {
                return loc.T($"{prefix}: WebP 可逆選択", $"{prefix}: WebP Lossless");
            }

            if (selectedQuality is float q)
            {
                return $"{prefix}: WebP Q{q:0}";
            }
        }

        if (fmt == NativeImageFormat.Jpeg && selectedQuality is float jq)
        {
            return flags.HasFlag(NativeDecisionFlags.TextGuardApplied)
                ? loc.T($"{prefix}: JPEG Q{jq:0} (文字保護 4:4:4)", $"{prefix}: JPEG Q{jq:0} (Text Guard 4:4:4)")
                : $"{prefix}: JPEG Q{jq:0}";
        }

        if (fmt == NativeImageFormat.Tiff)
        {
            return loc.T($"{prefix}: TIFF 可逆", $"{prefix}: TIFF Lossless");
        }

        return loc.T($"{prefix}: 最適化済み", $"{prefix}: Optimized");
    }

    public static string FormatQueueDecisionTag(
        NativeImageFormat fmt,
        float? selectedQuality,
        ushort selectedColors,
        NativeDecisionFlags flags,
        float? achievedSsim2)
    {
        if (!flags.HasFlag(NativeDecisionFlags.SmartUsed))
        {
            return string.Empty;
        }

        AppStrings loc = AppStrings.Current;
        bool autoFmt = flags.HasFlag(NativeDecisionFlags.FormatAutoSelected);
        string core = fmt switch
        {
            NativeImageFormat.Png when flags.HasFlag(NativeDecisionFlags.PngLowColorsLossless) =>
                autoFmt ? loc.T("→PNG 可逆", "→PNG Lossless") : loc.T("256色以下可逆", "<=256c Lossless"),
            NativeImageFormat.Png when flags.HasFlag(NativeDecisionFlags.PngFallbackLosslessQuality) =>
                autoFmt ? loc.T("→PNG 可逆", "→PNG Lossless") : loc.T("可逆保護", "Lossless Guard"),
            NativeImageFormat.Png when selectedColors > 0 =>
                autoFmt ? loc.T($"→PNG {selectedColors}色", $"→PNG {selectedColors}c") : loc.T($"{selectedColors}色", $"{selectedColors}c"),
            NativeImageFormat.WebP when flags.HasFlag(NativeDecisionFlags.WebPChoseLossless) =>
                autoFmt ? loc.T("→WebP可逆", "→WebP Lossless") : loc.T("WebP可逆", "WebP Lossless"),
            NativeImageFormat.WebP when selectedQuality is float wq =>
                autoFmt ? $"→WebP Q{wq:0}" : $"Q{wq:0}",
            NativeImageFormat.Jpeg when selectedQuality is float jq =>
                autoFmt ? $"→JPG Q{jq:0}" : $"Q{jq:0}",
            _ => string.Empty,
        };

        if (achievedSsim2 is float ssim2)
        {
            string qText = ssim2 >= 99.9f
                ? loc.T("品質100", "Q100")
                : loc.T($"品質{ssim2:0}", $"Score {ssim2:0}");
            return string.IsNullOrEmpty(core) ? qText : $"{core} · {qText}";
        }

        return core;
    }
}
