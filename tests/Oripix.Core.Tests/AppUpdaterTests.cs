using System.Net;
using System.Security.Cryptography;
using System.Text;
using Oripix.Core.Models;
using Oripix.Core.Services;
using Xunit;

namespace Oripix.Core.Tests;

public sealed class AppUpdaterTests : IDisposable
{
    private readonly string _tempDir = Path.Combine(
        Path.GetTempPath(),
        "oripix-updater-" + Guid.NewGuid().ToString("N")[..8]);

    public AppUpdaterTests()
    {
        Directory.CreateDirectory(_tempDir);
    }

    public void Dispose()
    {
        if (Directory.Exists(_tempDir))
        {
            try
            {
                Directory.Delete(_tempDir, recursive: true);
            }
            catch
            {
                // Best-effort temp cleanup.
            }
        }
    }

    [Theory]
    [InlineData("v1.2.0", "1.1.0", true)]
    [InlineData("1.1.1", "1.1.0", true)]
    [InlineData("v2.0.0", "1.9.9", true)]
    [InlineData("1.2.0", "1.2.0-rc.1", true)]
    [InlineData("1.2.0-beta.2", "1.2.0-beta.1", true)]
    [InlineData("v1.1.0", "1.1.0", false)]
    [InlineData("1.1.0+build123", "1.1.0", false)]
    [InlineData("v1.0.9", "1.1.0", false)]
    [InlineData("1.2.0-rc.1", "1.2.0", false)]
    [InlineData("not-a-version", "1.1.0", false)]
    [InlineData("v1.2.0", "", false)]
    public void IsNewerVersion_ComparesSemVerCorrectly(string latest, string current, bool expected)
    {
        Assert.Equal(expected, AppUpdater.IsNewerVersion(latest, current));
    }

    [Theory]
    [InlineData(false, 0, 1_700_000_000, false)]
    [InlineData(false, 1_699_000_000, 1_700_000_000, false)]
    [InlineData(true, 0, 1_700_000_000, true)]
    [InlineData(true, 1_700_000_000 - 86_399, 1_700_000_000, false)]
    [InlineData(true, 1_700_000_000 - 86_400, 1_700_000_000, true)]
    [InlineData(true, 1_700_000_000 - 100_000, 1_700_000_000, true)]
    [InlineData(true, 1_700_000_500, 1_700_000_000, false)]
    public void ShouldRunAutoCheck_Enforces24HourCooldown(
        bool autoCheckEnabled,
        long lastCheckEpoch,
        long nowEpoch,
        bool expected)
    {
        Assert.Equal(expected, AppUpdater.ShouldRunAutoCheck(autoCheckEnabled, lastCheckEpoch, nowEpoch));
    }

    [Fact]
    public void TryParseSha256FromChecksumText_SupportsStandardFormats()
    {
        const string hash = "8a13e7ea34e97cfb488b38ed20d14416b4b808b4f43fbb45627a06d359404d28";

        string gnuText = $"""
            # release checksums
            0000000000000000000000000000000000000000000000000000000000000000  other.zip
            {hash.ToUpperInvariant()}  Oripix.exe
            """;
        Assert.True(AppUpdater.TryParseSha256FromChecksumText(gnuText, "Oripix.exe", out string parsedGnu));
        Assert.Equal(hash, parsedGnu);

        string starText = $"{hash} *./dist/Oripix.exe\n";
        Assert.True(AppUpdater.TryParseSha256FromChecksumText(starText, "Oripix.exe", out string parsedStar));
        Assert.Equal(hash, parsedStar);

        string bsdText = $"SHA256 (Oripix.exe) = {hash}\n";
        Assert.True(AppUpdater.TryParseSha256FromChecksumText(bsdText, "Oripix.exe", out string parsedBsd));
        Assert.Equal(hash, parsedBsd);

        Assert.True(AppUpdater.TryParseSha256FromChecksumText(hash + "\r\n", "Oripix.exe", out string parsedBare));
        Assert.Equal(hash, parsedBare);
    }

    [Fact]
    public void TryParseSha256FromChecksumText_RejectsInvalidOrMissingTarget()
    {
        const string validHash = "8a13e7ea34e97cfb488b38ed20d14416b4b808b4f43fbb45627a06d359404d28";

        Assert.False(AppUpdater.TryParseSha256FromChecksumText("", "Oripix.exe", out _));
        Assert.False(AppUpdater.TryParseSha256FromChecksumText("not-a-hash  Oripix.exe", "Oripix.exe", out _));
        Assert.False(AppUpdater.TryParseSha256FromChecksumText("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz  Oripix.exe", "Oripix.exe", out _));
        Assert.False(AppUpdater.TryParseSha256FromChecksumText($"{validHash}  OtherApp.exe", "Oripix.exe", out _));
    }

    [Fact]
    public void TryParseAssetDigest_ValidatesSha256Prefix()
    {
        const string validHash = "8a13e7ea34e97cfb488b38ed20d14416b4b808b4f43fbb45627a06d359404d28";
        Assert.True(AppUpdater.TryParseAssetDigest($"sha256:{validHash.ToUpperInvariant()}", out string parsed));
        Assert.Equal(validHash, parsed);

        Assert.False(AppUpdater.TryParseAssetDigest(null, out _));
        Assert.False(AppUpdater.TryParseAssetDigest("md5:" + validHash, out _));
        Assert.False(AppUpdater.TryParseAssetDigest("sha256:1234", out _));
    }

    [Fact]
    public void ParseLatestReleaseJson_ExcludesDraftAndPrerelease()
    {
        const string draftJson = """
            {
              "tag_name": "v9.0.0",
              "draft": true,
              "prerelease": false,
              "assets": [
                { "name": "Oripix.exe", "browser_download_url": "https://example.com/Oripix.exe" }
              ]
            }
            """;
        const string prereleaseJson = """
            {
              "tag_name": "v9.0.0",
              "draft": false,
              "prerelease": true,
              "assets": [
                { "name": "Oripix.exe", "browser_download_url": "https://example.com/Oripix.exe" }
              ]
            }
            """;

        Assert.Equal(UpdateCheckStatus.UpToDate, AppUpdater.ParseLatestReleaseJson(draftJson, "1.1.0").Status);
        Assert.Equal(UpdateCheckStatus.UpToDate, AppUpdater.ParseLatestReleaseJson(prereleaseJson, "1.1.0").Status);
    }

    [Fact]
    public void ParseLatestReleaseJson_ExtractsExecutableChecksumAndDigest()
    {
        const string digest = "sha256:8a13e7ea34e97cfb488b38ed20d14416b4b808b4f43fbb45627a06d359404d28";
        string json = $$"""
            {
              "tag_name": "v1.2.0",
              "draft": false,
              "prerelease": false,
              "html_url": "https://github.com/dekunocode/Oripix/releases/tag/v1.2.0",
              "body": "Release notes",
              "assets": [
                {
                  "name": "Oripix.exe",
                  "browser_download_url": "https://github.com/dekunocode/Oripix/releases/download/v1.2.0/Oripix.exe",
                  "digest": "{{digest}}",
                  "size": 123456
                },
                {
                  "name": "SHA256SUMS.txt",
                  "browser_download_url": "https://github.com/dekunocode/Oripix/releases/download/v1.2.0/SHA256SUMS.txt"
                }
              ]
            }
            """;

        UpdateCheckResult result = AppUpdater.ParseLatestReleaseJson(json, "1.1.0");
        Assert.Equal(UpdateCheckStatus.UpdateAvailable, result.Status);
        Assert.NotNull(result.Release);
        Assert.Equal("1.2.0", result.Release!.Version);
        Assert.Equal("https://github.com/dekunocode/Oripix/releases/download/v1.2.0/Oripix.exe", result.Release.DownloadUrl);
        Assert.Equal("https://github.com/dekunocode/Oripix/releases/download/v1.2.0/SHA256SUMS.txt", result.Release.ChecksumUrl);
        Assert.Equal(digest, result.Release.AssetSha256Digest);
        Assert.Equal(123456, result.Release.AssetSizeBytes);
    }

    [Fact]
    public void CleanupOldExecutable_RemovesOldFileIfPresent()
    {
        string exePath = Path.Combine(_tempDir, "Oripix.exe");
        string oldPath = exePath + ".old";
        File.WriteAllText(exePath, "current");
        File.WriteAllText(oldPath, "previous");

        Assert.True(AppUpdater.CleanupOldExecutable(exePath));
        Assert.False(File.Exists(oldPath));
        Assert.True(File.Exists(exePath));
        Assert.False(AppUpdater.CleanupOldExecutable(exePath));
    }

    [Fact]
    public void ReplaceExecutableWithRollback_SwapsFilesAndRollsBackOnFailure()
    {
        // Happy path
        string exePath = Path.Combine(_tempDir, "Oripix.exe");
        string partPath = exePath + ".part";
        string oldPath = exePath + ".old";
        File.WriteAllText(exePath, "v1.1.0-binary");
        File.WriteAllText(partPath, "v1.2.0-binary");

        var (ok, rolledBack, err) = AppUpdater.ReplaceExecutableWithRollback(exePath, partPath);
        Assert.True(ok, err);
        Assert.False(rolledBack);
        Assert.Equal("v1.2.0-binary", File.ReadAllText(exePath));
        Assert.Equal("v1.1.0-binary", File.ReadAllText(oldPath));
        Assert.False(File.Exists(partPath));

        // Failure on second move -> rollback restores original exe
        string exePath2 = Path.Combine(_tempDir, "OripixRollback.exe");
        string partPath2 = exePath2 + ".part";
        string oldPath2 = exePath2 + ".old";
        File.WriteAllText(exePath2, "original-exe");
        File.WriteAllText(partPath2, "new-exe");

        int moveCount = 0;
        var (ok2, rolledBack2, _) = AppUpdater.ReplaceExecutableWithRollback(
            exePath2,
            partPath2,
            moveFile: (src, dst) =>
            {
                moveCount++;
                if (moveCount == 2)
                {
                    throw new IOException("Simulated rename failure");
                }

                File.Move(src, dst, overwrite: false);
            });

        Assert.False(ok2);
        Assert.True(rolledBack2);
        Assert.True(File.Exists(exePath2));
        Assert.Equal("original-exe", File.ReadAllText(exePath2));
        Assert.False(File.Exists(oldPath2));
        Assert.False(File.Exists(partPath2));
    }

    [Fact]
    public async Task ApplySelfUpdateAsync_VerifiesSha256FromChecksumFileAndReplacesExe()
    {
        string exePath = Path.Combine(_tempDir, "Oripix.exe");
        File.WriteAllBytes(exePath, Encoding.UTF8.GetBytes("old-binary-v1.1.0"));

        byte[] newBinary = Encoding.UTF8.GetBytes("new-binary-v1.2.0-verified");
        string expectedHash = Convert.ToHexString(SHA256.HashData(newBinary)).ToLowerInvariant();
        string checksumContent = $"{expectedHash}  Oripix.exe\n";

        using var handler = new StubHttpMessageHandler(new Dictionary<string, (HttpStatusCode, byte[])>
        {
            ["https://example.test/SHA256SUMS.txt"] = (HttpStatusCode.OK, Encoding.UTF8.GetBytes(checksumContent)),
            ["https://example.test/Oripix.exe"] = (HttpStatusCode.OK, newBinary),
        });
        using var http = new HttpClient(handler);

        var release = new UpdateReleaseInfo(
            TagName: "v1.2.0",
            Version: "1.2.0",
            DownloadUrl: "https://example.test/Oripix.exe",
            ChecksumUrl: "https://example.test/SHA256SUMS.txt",
            AssetSha256Digest: null,
            ReleasePageUrl: AppUpdater.FallbackUrl,
            AssetSizeBytes: newBinary.Length,
            ReleaseNotes: string.Empty);

        UpdateApplyResult result = await AppUpdater.ApplySelfUpdateAsync(
            release,
            currentExecutablePath: exePath,
            httpClient: http,
            launchNewProcess: false);

        Assert.True(result.IsSuccess, result.ErrorMessage);
        Assert.Equal(newBinary, File.ReadAllBytes(exePath));
        Assert.True(File.Exists(exePath + ".old"));
        Assert.False(File.Exists(exePath + ".part"));
    }

    [Fact]
    public async Task ApplySelfUpdateAsync_RejectsSha256MismatchAndDeletesPartFile()
    {
        string exePath = Path.Combine(_tempDir, "Oripix.exe");
        byte[] originalBinary = Encoding.UTF8.GetBytes("original-binary-v1.1.0");
        File.WriteAllBytes(exePath, originalBinary);

        byte[] tamperedBinary = Encoding.UTF8.GetBytes("tampered-binary");
        string wrongHash = new('a', 64);

        using var handler = new StubHttpMessageHandler(new Dictionary<string, (HttpStatusCode, byte[])>
        {
            ["https://example.test/SHA256SUMS.txt"] = (HttpStatusCode.OK, Encoding.UTF8.GetBytes($"{wrongHash}  Oripix.exe\n")),
            ["https://example.test/Oripix.exe"] = (HttpStatusCode.OK, tamperedBinary),
        });
        using var http = new HttpClient(handler);

        var release = new UpdateReleaseInfo(
            TagName: "v1.2.0",
            Version: "1.2.0",
            DownloadUrl: "https://example.test/Oripix.exe",
            ChecksumUrl: "https://example.test/SHA256SUMS.txt",
            AssetSha256Digest: null,
            ReleasePageUrl: AppUpdater.FallbackUrl,
            AssetSizeBytes: tamperedBinary.Length,
            ReleaseNotes: string.Empty);

        UpdateApplyResult result = await AppUpdater.ApplySelfUpdateAsync(
            release,
            currentExecutablePath: exePath,
            httpClient: http,
            launchNewProcess: false);

        Assert.False(result.IsSuccess);
        Assert.Equal(UpdateApplyOutcome.ChecksumMismatch, result.Outcome);
        Assert.Equal(AppUpdater.FallbackUrl, result.FallbackUrl);
        Assert.Equal(originalBinary, File.ReadAllBytes(exePath));
        Assert.False(File.Exists(exePath + ".part"));
        Assert.False(File.Exists(exePath + ".old"));
    }

    [Fact]
    public async Task ApplySelfUpdateAsync_RejectsMissingChecksumAndLeavesExeIntact()
    {
        string exePath = Path.Combine(_tempDir, "Oripix.exe");
        byte[] originalBinary = Encoding.UTF8.GetBytes("original-binary-v1.1.0");
        File.WriteAllBytes(exePath, originalBinary);

        using var handler = new StubHttpMessageHandler(new Dictionary<string, (HttpStatusCode, byte[])>());
        using var http = new HttpClient(handler);

        var release = new UpdateReleaseInfo(
            TagName: "v1.2.0",
            Version: "1.2.0",
            DownloadUrl: "https://example.test/Oripix.exe",
            ChecksumUrl: null,
            AssetSha256Digest: null,
            ReleasePageUrl: AppUpdater.FallbackUrl,
            AssetSizeBytes: null,
            ReleaseNotes: string.Empty);

        UpdateApplyResult result = await AppUpdater.ApplySelfUpdateAsync(
            release,
            currentExecutablePath: exePath,
            httpClient: http,
            launchNewProcess: false);

        Assert.False(result.IsSuccess);
        Assert.Equal(UpdateApplyOutcome.ChecksumMissing, result.Outcome);
        Assert.Equal(originalBinary, File.ReadAllBytes(exePath));
        Assert.False(File.Exists(exePath + ".part"));
    }

    [Fact]
    public void AppSettings_LegacyJsonWithoutUpdateFields_LoadsDefaultsAndRoundTrips()
    {
        string path = Path.Combine(_tempDir, "legacy-settings.json");
        File.WriteAllText(path, """{ "Preset": "SmartAuto", "Language": "Japanese" }""");

        AppSettings loaded = AppSettingsService.Load(path);
        Assert.True(loaded.AutoCheckUpdates);
        Assert.Equal(0L, loaded.LastUpdateCheckEpoch);

        AppSettings updated = loaded with
        {
            AutoCheckUpdates = false,
            LastUpdateCheckEpoch = 1_760_000_123L,
        };
        AppSettingsService.Save(updated, path);

        AppSettings reloaded = AppSettingsService.Load(path);
        Assert.False(reloaded.AutoCheckUpdates);
        Assert.Equal(1_760_000_123L, reloaded.LastUpdateCheckEpoch);
    }

    private sealed class StubHttpMessageHandler(Dictionary<string, (HttpStatusCode Status, byte[] Body)> responses)
        : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            string url = request.RequestUri?.ToString() ?? string.Empty;
            if (responses.TryGetValue(url, out var entry))
            {
                return Task.FromResult(new HttpResponseMessage(entry.Status)
                {
                    Content = new ByteArrayContent(entry.Body),
                });
            }

            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.NotFound));
        }
    }
}
