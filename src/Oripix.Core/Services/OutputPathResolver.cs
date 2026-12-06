using Oripix.Core.Interop;
using Oripix.Core.Localization;
using Oripix.Core.Models;

namespace Oripix.Core.Services;

public static class OutputPathResolver
{
    public static string Resolve(
        DiscoveredImage item,
        OutputOptions options,
        NativeImageFormat resolvedOutputFormat = NativeImageFormat.Auto)
    {
        ArgumentNullException.ThrowIfNull(item);
        ArgumentNullException.ThrowIfNull(options);

        string sourcePath = Path.GetFullPath(item.FullPath);
        string ext = ResolveExtension(sourcePath, resolvedOutputFormat);

        return options.Mode switch
        {
            OutputMode.OverwriteOriginal => ResolveOverwrite(sourcePath, ext),
            OutputMode.SameFolderWithSuffix => ResolveSameFolderWithSuffix(sourcePath, ext, options.Suffix),
            OutputMode.OutputFolder => ResolveOutputFolder(item, sourcePath, ext, options),
            _ => throw new ArgumentOutOfRangeException(nameof(options), options.Mode, "Unsupported output mode."),
        };
    }

    private static string ResolveExtension(string sourcePath, NativeImageFormat resolvedOutputFormat)
    {
        string sourceExt = Path.GetExtension(sourcePath);
        if (resolvedOutputFormat == NativeImageFormat.Auto)
        {
            return sourceExt;
        }

        NativeImageFormat sourceFormat = FileDiscoveryService.GuessFormatFromExtension(sourcePath);
        if (sourceFormat == resolvedOutputFormat)
        {
            return sourceExt;
        }

        return resolvedOutputFormat switch
        {
            NativeImageFormat.Png => ".png",
            NativeImageFormat.Jpeg => ".jpg",
            NativeImageFormat.WebP => ".webp",
            NativeImageFormat.Tiff => ".tif",
            NativeImageFormat.Bmp => ".bmp",
            NativeImageFormat.Gif => ".gif",
            _ => sourceExt,
        };
    }

    private static string ResolveOverwrite(string sourcePath, string ext)
    {
        string dir = Path.GetDirectoryName(sourcePath) ?? string.Empty;
        string name = Path.GetFileNameWithoutExtension(sourcePath);
        return Path.Combine(dir, name + ext);
    }

    private static string ResolveSameFolderWithSuffix(string sourcePath, string ext, string suffix)
    {
        string dir = Path.GetDirectoryName(sourcePath) ?? string.Empty;
        string name = Path.GetFileNameWithoutExtension(sourcePath);
        string effectiveSuffix = string.IsNullOrWhiteSpace(suffix) ? "_min" : suffix;
        return Path.Combine(dir, name + effectiveSuffix + ext);
    }

    private static string ResolveOutputFolder(
        DiscoveredImage item,
        string sourcePath,
        string ext,
        OutputOptions options)
    {
        if (string.IsNullOrWhiteSpace(options.OutputDirectory))
        {
            throw new InvalidOperationException(AppStrings.Current.T("出力先フォルダが指定されていません。", "Output folder is not specified."));
        }

        string outRoot = Path.GetFullPath(options.OutputDirectory);
        string fileName = Path.GetFileNameWithoutExtension(sourcePath) + ext;

        if (options.PreserveFolderStructure && !string.IsNullOrWhiteSpace(item.BaseRootDirectory))
        {
            string baseRoot = Path.GetFullPath(item.BaseRootDirectory);
            string relative = Path.GetRelativePath(baseRoot, sourcePath);
            if (!Path.IsPathRooted(relative) && !relative.StartsWith("..", StringComparison.Ordinal))
            {
                string? relDir = Path.GetDirectoryName(relative);
                return string.IsNullOrEmpty(relDir)
                    ? Path.Combine(outRoot, fileName)
                    : Path.Combine(outRoot, relDir, fileName);
            }
        }

        return Path.Combine(outRoot, fileName);
    }
}
