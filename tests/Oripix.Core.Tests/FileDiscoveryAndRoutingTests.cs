using Oripix.Core.Models;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class FileDiscoveryAndRoutingTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-discovery-" + Guid.NewGuid().ToString("N")[..8]);

    public FileDiscoveryAndRoutingTests()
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
    public void Discover_RecursesFolders_FiltersUnsupported_AndDeduplicates()
    {
        string subDir = Path.Combine(_tempDir, "nested", "icons");
        Directory.CreateDirectory(subDir);

        string png1 = Path.Combine(_tempDir, "hero.png");
        string png2 = Path.Combine(subDir, "icon.PNG");
        string jpg1 = Path.Combine(subDir, "photo.jpeg");
        string webp1 = Path.Combine(subDir, "banner.webp");
        string tiff1 = Path.Combine(subDir, "scan.tiff");
        string txt = Path.Combine(subDir, "readme.txt");

        File.WriteAllBytes(png1, TestPngBuilder.CreateSolidTinyPng());
        File.WriteAllBytes(png2, TestPngBuilder.CreateSolidTinyPng());
        File.WriteAllBytes(jpg1, [0xFF, 0xD8, 0xFF]);
        File.WriteAllBytes(webp1, [0x52, 0x49, 0x46, 0x46]);
        File.WriteAllBytes(tiff1, [0x49, 0x49, 0x2A, 0x00]);
        File.WriteAllText(txt, "ignore me");

        var existing = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { png1 };
        var found = FileDiscoveryService.Discover([_tempDir, png2], existing);

        Assert.Equal(4, found.Count);
        Assert.Contains(found, f => f.FullPath == Path.GetFullPath(png2));
        Assert.Contains(found, f => f.FullPath == Path.GetFullPath(jpg1));
        Assert.Contains(found, f => f.FullPath == Path.GetFullPath(webp1));
        Assert.Contains(found, f => f.FullPath == Path.GetFullPath(tiff1));
        Assert.All(found, f => Assert.Equal(Path.GetFullPath(_tempDir), f.BaseRootDirectory));
    }

    [Fact]
    public void OutputPathResolver_ResolvesAllThreeModes()
    {
        string root = Path.Combine(_tempDir, "input");
        string file = Path.Combine(root, "sub", "sprite.png");
        var item = new DiscoveredImage(file, root, 1024);

        string sameFolder = OutputPathResolver.Resolve(item, new OutputOptions
        {
            Mode = OutputMode.SameFolderWithSuffix,
            Suffix = "_opt",
        });
        Assert.Equal(Path.Combine(root, "sub", "sprite_opt.png"), sameFolder);

        string outRoot = Path.Combine(_tempDir, "out");
        string withTree = OutputPathResolver.Resolve(item, new OutputOptions
        {
            Mode = OutputMode.OutputFolder,
            OutputDirectory = outRoot,
            PreserveFolderStructure = true,
        });
        Assert.Equal(Path.Combine(outRoot, "sub", "sprite.png"), withTree);

        string flat = OutputPathResolver.Resolve(item, new OutputOptions
        {
            Mode = OutputMode.OutputFolder,
            OutputDirectory = outRoot,
            PreserveFolderStructure = false,
        });
        Assert.Equal(Path.Combine(outRoot, "sprite.png"), flat);

        string overwrite = OutputPathResolver.Resolve(item, new OutputOptions
        {
            Mode = OutputMode.OverwriteOriginal,
        });
        Assert.Equal(Path.GetFullPath(file), overwrite);

        string converted = OutputPathResolver.Resolve(
            item,
            new OutputOptions { Mode = OutputMode.SameFolderWithSuffix, Suffix = "_min" },
            Oripix.Core.Interop.NativeImageFormat.WebP);
        Assert.Equal(Path.Combine(root, "sub", "sprite_min.webp"), converted);
    }
}
