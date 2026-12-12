using System.Globalization;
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
            ? string.Format(CultureInfo.InvariantCulture, "{0:N0} B", bytes)
            : string.Format(CultureInfo.InvariantCulture, "{0:0.##} {1}", value, units[unitIndex]);
    }

    public static string FormatSavingsPercent(long originalBytes, long outputBytes)
    {
        if (originalBytes <= 0)
        {
            return "0.0%";
        }

        double ratio = (double)(originalBytes - outputBytes) / originalBytes * 100.0;
        return ratio >= 0
            ? string.Format(CultureInfo.InvariantCulture, "-{0:0.0}%", ratio)
            : string.Format(CultureInfo.InvariantCulture, "+{0:0.0}%", Math.Abs(ratio));
    }

    public static string FormatPerceptualQualityLabel(float ssim2)
    {
        AppStrings loc = AppStrings.Current;
        if (ssim2 >= 99.9f)
        {
            return loc.Get("quality.lossless_100");
        }

        string tier = ssim2 switch
        {
            >= 88.0f => loc.Get("quality.tier_near_lossless"),
            >= 80.0f => loc.Get("quality.tier_high"),
            >= 72.0f => loc.Get("quality.tier_balanced"),
            _ => loc.Get("quality.tier_compact"),
        };

        return loc.Format("quality.score_label", ssim2, tier);
    }

    public static string FormatDecisionSummary(
        NativeImageFormat fmt,
        float? selectedQuality,
        ushort selectedColors,
        ushort paletteColors,
        NativeDecisionFlags flags,
        bool includePrefix = true)
    {
        if (!flags.HasFlag(NativeDecisionFlags.SmartUsed))
        {
            return string.Empty;
        }

        AppStrings loc = AppStrings.Current;
        string body = FormatDecisionBody(loc, fmt, selectedQuality, selectedColors, paletteColors, flags);
        if (!includePrefix)
        {
            return body;
        }

        string prefix = flags.HasFlag(NativeDecisionFlags.FormatAutoSelected)
            ? loc.Get("decision.prefix_best")
            : flags.HasFlag(NativeDecisionFlags.FastPreviewEstimate)
                ? loc.Get("decision.prefix_est")
                : loc.Get("decision.prefix_auto");

        return loc.Format("decision.with_prefix", prefix, body);
    }

    private static string FormatDecisionBody(
        AppStrings loc,
        NativeImageFormat fmt,
        float? selectedQuality,
        ushort selectedColors,
        ushort paletteColors,
        NativeDecisionFlags flags)
    {
        if (fmt == NativeImageFormat.Png)
        {
            if (flags.HasFlag(NativeDecisionFlags.PngLowColorsLossless))
            {
                return loc.Get("decision.png_low_colors");
            }

            if (flags.HasFlag(NativeDecisionFlags.PngFallbackLosslessQuality))
            {
                return loc.Get("decision.png_lossless_guard");
            }

            ushort colors = selectedColors > 0 ? selectedColors : paletteColors;
            if (colors > 0)
            {
                return flags.HasFlag(NativeDecisionFlags.TextGuardApplied)
                    ? loc.Format("decision.png_colors_text_guard", colors)
                    : loc.Format("decision.png_colors", colors);
            }

            return loc.Get("decision.png_lossless");
        }

        if (fmt == NativeImageFormat.WebP)
        {
            if (flags.HasFlag(NativeDecisionFlags.WebPChoseLossless))
            {
                return loc.Get("decision.webp_lossless");
            }

            if (selectedQuality is float q)
            {
                return loc.Format("decision.webp_quality", q);
            }
        }

        if (fmt == NativeImageFormat.Jpeg && selectedQuality is float jq)
        {
            return flags.HasFlag(NativeDecisionFlags.TextGuardApplied)
                ? loc.Format("decision.jpeg_quality_text_guard", jq)
                : loc.Format("decision.jpeg_quality", jq);
        }

        if (fmt == NativeImageFormat.Tiff)
        {
            return loc.Get("decision.tiff_lossless");
        }

        return loc.Get("decision.optimized");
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
                autoFmt ? loc.Get("decision.queue_auto_png_lossless") : loc.Get("decision.queue_png_low_colors"),
            NativeImageFormat.Png when flags.HasFlag(NativeDecisionFlags.PngFallbackLosslessQuality) =>
                autoFmt ? loc.Get("decision.queue_auto_png_lossless") : loc.Get("decision.queue_lossless_guard"),
            NativeImageFormat.Png when selectedColors > 0 =>
                autoFmt
                    ? loc.Format("decision.queue_auto_png_colors", selectedColors)
                    : loc.Format("decision.queue_png_colors", selectedColors),
            NativeImageFormat.WebP when flags.HasFlag(NativeDecisionFlags.WebPChoseLossless) =>
                autoFmt ? loc.Get("decision.queue_auto_webp_lossless") : loc.Get("decision.queue_webp_lossless"),
            NativeImageFormat.WebP when selectedQuality is float wq =>
                autoFmt
                    ? string.Format(CultureInfo.InvariantCulture, "→WebP Q{0:0}", wq)
                    : string.Format(CultureInfo.InvariantCulture, "Q{0:0}", wq),
            NativeImageFormat.Jpeg when selectedQuality is float jq =>
                autoFmt
                    ? string.Format(CultureInfo.InvariantCulture, "→JPG Q{0:0}", jq)
                    : string.Format(CultureInfo.InvariantCulture, "Q{0:0}", jq),
            _ => string.Empty,
        };

        if (achievedSsim2 is float ssim2)
        {
            string qText = ssim2 >= 99.9f
                ? loc.Get("decision.queue_score_100")
                : loc.Format("decision.queue_score", ssim2);
            return string.IsNullOrEmpty(core) ? qText : $"{core} · {qText}";
        }

        return core;
    }

    public static string? GetErrorKeyForStatus(NativeStatusCode status) => status switch
    {
        NativeStatusCode.ErrInvalidArg => "error.native.invalid_arg",
        NativeStatusCode.ErrUnsupportedFormat => "error.native.unsupported_format",
        NativeStatusCode.ErrDecodeFailed => "error.native.decode_failed",
        NativeStatusCode.ErrEncodeFailed => "error.native.encode_failed",
        NativeStatusCode.ErrCancelled => "error.cancelled",
        NativeStatusCode.ErrAbiMismatch => "error.native.abi_mismatch",
        NativeStatusCode.ErrInternalPanic => "error.native.internal_panic",
        _ => null,
    };

    public static string FormatErrorMessage(
        NativeStatusCode status,
        string? errorKey = null,
        string? rawDetail = null)
    {
        AppStrings loc = AppStrings.Current;
        string? resolvedKey = !string.IsNullOrWhiteSpace(errorKey)
            ? errorKey
            : GetErrorKeyForStatus(status);

        if (string.IsNullOrWhiteSpace(resolvedKey))
        {
            return rawDetail ?? string.Empty;
        }

        string localized = loc.Get(resolvedKey);
        if (!string.IsNullOrWhiteSpace(errorKey) || status == NativeStatusCode.ErrCancelled)
        {
            return localized;
        }

        if (string.IsNullOrWhiteSpace(rawDetail)
            || string.Equals(rawDetail.Trim(), localized.Trim(), StringComparison.OrdinalIgnoreCase))
        {
            return localized;
        }

        return loc.Format("error.with_detail", localized, rawDetail.Trim());
    }
}
