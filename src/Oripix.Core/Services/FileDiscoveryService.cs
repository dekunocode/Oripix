using Oripix.Core.Interop;
using Oripix.Core.Models;

namespace Oripix.Core.Services;

public static class FileDiscoveryService
{
    private static readonly HashSet<string> SupportedExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".png",
        ".jpg",
        ".jpeg",
        ".jfif",
        ".webp",
        ".tif",
        ".tiff",
        ".bmp",
        ".gif",
    };

    public static bool IsSupportedFile(string path)
    {
        string ext = Path.GetExtension(path);
        return !string.IsNullOrEmpty(ext) && SupportedExtensions.Contains(ext);
    }

    public static NativeImageFormat GuessFormatFromExtension(string path)
    {
        string ext = Path.GetExtension(path).ToLowerInvariant();
        return ext switch
        {
            ".png" => NativeImageFormat.Png,
            ".jpg" or ".jpeg" or ".jfif" => NativeImageFormat.Jpeg,
            ".webp" => NativeImageFormat.WebP,
            ".tif" or ".tiff" => NativeImageFormat.Tiff,
            ".bmp" => NativeImageFormat.Bmp,
            ".gif" => NativeImageFormat.Gif,
            _ => NativeImageFormat.Auto,
        };
    }

    public static IReadOnlyList<DiscoveredImage> Discover(
        IEnumerable<string> inputPaths,
        IEnumerable<string>? existingPaths = null,
        bool isClipboardStaging = false)
    {
        var seen = existingPaths is null
            ? new HashSet<string>(StringComparer.OrdinalIgnoreCase)
            : new HashSet<string>(existingPaths, StringComparer.OrdinalIgnoreCase);

        var discovered = new List<DiscoveredImage>();
        var enumOptions = new EnumerationOptions
        {
            RecurseSubdirectories = true,
            IgnoreInaccessible = true,
            ReturnSpecialDirectories = false,
            AttributesToSkip = FileAttributes.ReparsePoint,
        };

        foreach (string rawPath in inputPaths)
        {
            if (string.IsNullOrWhiteSpace(rawPath))
            {
                continue;
            }

            string fullPath;
            try
            {
                fullPath = Path.GetFullPath(rawPath);
            }
            catch
            {
                continue;
            }

            if (File.Exists(fullPath))
            {
                if (IsSupportedFile(fullPath) && seen.Add(fullPath))
                {
                    long len = TryGetLength(fullPath);
                    if (len >= 0)
                    {
                        discovered.Add(new DiscoveredImage(fullPath, null, len, isClipboardStaging));
                    }
                }
            }
            else if (Directory.Exists(fullPath))
            {
                try
                {
                    foreach (string file in Directory.EnumerateFiles(fullPath, "*", enumOptions))
                    {
                        if (!IsSupportedFile(file))
                        {
                            continue;
                        }

                        string normalizedFile = Path.GetFullPath(file);
                        if (!seen.Add(normalizedFile))
                        {
                            continue;
                        }

                        long len = TryGetLength(normalizedFile);
                        if (len >= 0)
                        {
                            discovered.Add(new DiscoveredImage(normalizedFile, fullPath, len, isClipboardStaging));
                        }
                    }
                }
                catch
                {
                    // Skip unreadable directory subtree.
                }
            }
        }

        return discovered;
    }

    private static long TryGetLength(string path)
    {
        try
        {
            return new FileInfo(path).Length;
        }
        catch
        {
            return -1;
        }
    }
}
