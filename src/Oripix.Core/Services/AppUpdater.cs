using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;

namespace Oripix.Core.Services;

public enum UpdateCheckStatus
{
    UpToDate,
    UpdateAvailable,
    Failed,
}

public enum UpdateStage
{
    Preparing,
    DownloadingChecksum,
    DownloadingPackage,
    VerifyingChecksum,
    ReplacingExecutable,
    Launching,
}

public enum UpdateApplyOutcome
{
    Succeeded,
    GuardedWhileBusy,
    InvalidExecutablePath,
    PermissionDenied,
    ChecksumMissing,
    ChecksumMismatch,
    DownloadFailed,
    ReplaceFailed,
    LaunchFailed,
    Cancelled,
}

public readonly record struct UpdateProgress(
    UpdateStage Stage,
    long BytesReceived,
    long? TotalBytes)
{
    public double? Percent => TotalBytes is > 0
        ? Math.Clamp((double)BytesReceived * 100.0 / TotalBytes.Value, 0.0, 100.0)
        : null;
}

public sealed record UpdateReleaseInfo(
    string TagName,
    string Version,
    string DownloadUrl,
    string? ChecksumUrl,
    string? AssetSha256Digest,
    string ReleasePageUrl,
    long? AssetSizeBytes,
    string ReleaseNotes);

public sealed record UpdateCheckResult(
    UpdateCheckStatus Status,
    string CurrentVersion,
    UpdateReleaseInfo? Release = null,
    string? ErrorMessage = null);

public sealed record UpdateApplyResult(
    UpdateApplyOutcome Outcome,
    string FallbackUrl,
    string? ErrorMessage = null,
    bool RolledBack = false)
{
    public bool IsSuccess => Outcome == UpdateApplyOutcome.Succeeded;
}

public readonly struct SemVer : IComparable<SemVer>, IEquatable<SemVer>
{
    public int Major { get; }
    public int Minor { get; }
    public int Patch { get; }
    public int Revision { get; }
    public string? PreRelease { get; }

    public SemVer(int major, int minor, int patch, int revision = 0, string? preRelease = null)
    {
        Major = major;
        Minor = minor;
        Patch = patch;
        Revision = revision;
        PreRelease = string.IsNullOrWhiteSpace(preRelease) ? null : preRelease.Trim();
    }

    public static bool TryParse(string? raw, out SemVer version)
    {
        version = default;
        if (string.IsNullOrWhiteSpace(raw))
        {
            return false;
        }

        string s = raw.Trim();
        if (s.StartsWith('v') || s.StartsWith('V'))
        {
            s = s[1..];
        }

        int plusIdx = s.IndexOf('+');
        if (plusIdx >= 0)
        {
            s = s[..plusIdx];
        }

        string? preRelease = null;
        int dashIdx = s.IndexOf('-');
        if (dashIdx >= 0)
        {
            preRelease = s[(dashIdx + 1)..];
            if (string.IsNullOrWhiteSpace(preRelease))
            {
                return false;
            }

            s = s[..dashIdx];
        }

        string[] parts = s.Split('.');
        if (parts.Length < 2 || parts.Length > 4)
        {
            return false;
        }

        if (!int.TryParse(parts[0], NumberStyles.None, CultureInfo.InvariantCulture, out int major)
            || !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out int minor))
        {
            return false;
        }

        int patch = 0;
        int revision = 0;
        if (parts.Length >= 3 && !int.TryParse(parts[2], NumberStyles.None, CultureInfo.InvariantCulture, out patch))
        {
            return false;
        }

        if (parts.Length == 4 && !int.TryParse(parts[3], NumberStyles.None, CultureInfo.InvariantCulture, out revision))
        {
            return false;
        }

        version = new SemVer(major, minor, patch, revision, preRelease);
        return true;
    }

    public int CompareTo(SemVer other)
    {
        int cmp = Major.CompareTo(other.Major);
        if (cmp != 0) return cmp;
        cmp = Minor.CompareTo(other.Minor);
        if (cmp != 0) return cmp;
        cmp = Patch.CompareTo(other.Patch);
        if (cmp != 0) return cmp;
        cmp = Revision.CompareTo(other.Revision);
        if (cmp != 0) return cmp;

        bool thisHasPre = !string.IsNullOrEmpty(PreRelease);
        bool otherHasPre = !string.IsNullOrEmpty(other.PreRelease);
        if (!thisHasPre && !otherHasPre) return 0;
        if (!thisHasPre) return 1;
        if (!otherHasPre) return -1;

        string[] left = PreRelease!.Split('.');
        string[] right = other.PreRelease!.Split('.');
        int len = Math.Min(left.Length, right.Length);
        for (int i = 0; i < len; i++)
        {
            bool lNum = int.TryParse(left[i], NumberStyles.None, CultureInfo.InvariantCulture, out int li);
            bool rNum = int.TryParse(right[i], NumberStyles.None, CultureInfo.InvariantCulture, out int ri);

            if (lNum && rNum)
            {
                cmp = li.CompareTo(ri);
            }
            else if (lNum)
            {
                cmp = -1;
            }
            else if (rNum)
            {
                cmp = 1;
            }
            else
            {
                cmp = string.CompareOrdinal(left[i], right[i]);
            }

            if (cmp != 0) return cmp;
        }

        return left.Length.CompareTo(right.Length);
    }

    public bool Equals(SemVer other) => CompareTo(other) == 0;
    public override bool Equals(object? obj) => obj is SemVer other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Major, Minor, Patch, Revision, PreRelease);
    public static bool operator >(SemVer left, SemVer right) => left.CompareTo(right) > 0;
    public static bool operator <(SemVer left, SemVer right) => left.CompareTo(right) < 0;
    public static bool operator >=(SemVer left, SemVer right) => left.CompareTo(right) >= 0;
    public static bool operator <=(SemVer left, SemVer right) => left.CompareTo(right) <= 0;
    public static bool operator ==(SemVer left, SemVer right) => left.Equals(right);
    public static bool operator !=(SemVer left, SemVer right) => !left.Equals(right);

    public override string ToString()
    {
        string core = Revision > 0
            ? $"{Major}.{Minor}.{Patch}.{Revision}"
            : $"{Major}.{Minor}.{Patch}";
        return string.IsNullOrEmpty(PreRelease) ? core : $"{core}-{PreRelease}";
    }
}

public static class AppUpdater
{
    public const string RepoOwner = "dekunocode";
    public const string RepoName = "Oripix";
    public const string AssetFileName = "Oripix.exe";
    public const string ChecksumFileName = "SHA256SUMS.txt";
    public const string FallbackUrl = "https://inakabito.net/apps/oripix/";
    public static readonly string LatestReleaseApiUrl = $"https://api.github.com/repos/{RepoOwner}/{RepoName}/releases/latest";

    public const long AutoCheckCooldownSeconds = 24L * 60L * 60L;
    public static readonly TimeSpan StartupCheckTimeout = TimeSpan.FromSeconds(3);
    public static readonly TimeSpan ManualCheckTimeout = TimeSpan.FromSeconds(10);
    public static readonly TimeSpan DownloadTimeout = TimeSpan.FromMinutes(5);

    private static readonly string[] ChecksumAssetCandidates =
    [
        ChecksumFileName,
        $"{AssetFileName}.sha256",
        $"{AssetFileName}.sha256sum",
        "checksums.txt",
        "SHA256SUMS",
    ];

    private static readonly HttpClient SharedHttpClient = CreateDefaultHttpClient();

    private static HttpClient CreateDefaultHttpClient()
    {
        var handler = new SocketsHttpHandler
        {
            PooledConnectionLifetime = TimeSpan.FromMinutes(2),
            AutomaticDecompression = System.Net.DecompressionMethods.GZip | System.Net.DecompressionMethods.Deflate,
        };
        return new HttpClient(handler)
        {
            Timeout = Timeout.InfiniteTimeSpan,
        };
    }

    public static string GetCurrentAppVersion()
    {
        Assembly? entry = Assembly.GetEntryAssembly() ?? typeof(AppUpdater).Assembly;
        string? infoVer = entry.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (!string.IsNullOrWhiteSpace(infoVer))
        {
            int plusIdx = infoVer.IndexOf('+');
            string cleaned = plusIdx >= 0 ? infoVer[..plusIdx] : infoVer;
            if (SemVer.TryParse(cleaned, out SemVer parsed))
            {
                return parsed.ToString();
            }
        }

        Version? asmVer = entry.GetName().Version;
        if (asmVer is not null)
        {
            int patch = Math.Max(0, asmVer.Build);
            return $"{asmVer.Major}.{asmVer.Minor}.{patch}";
        }

        return "1.0.0";
    }

    public static bool CleanupOldExecutable(string? currentExecutablePath = null)
    {
        try
        {
            string? exePath = string.IsNullOrWhiteSpace(currentExecutablePath)
                ? Environment.ProcessPath
                : currentExecutablePath;
            if (string.IsNullOrWhiteSpace(exePath))
            {
                return false;
            }

            string oldPath = exePath + ".old";
            if (!File.Exists(oldPath))
            {
                return false;
            }

            File.Delete(oldPath);
            return true;
        }
        catch
        {
            return false;
        }
    }

    public static bool ShouldRunAutoCheck(bool autoCheckEnabled, long lastCheckEpochSeconds, long? nowEpochSeconds = null)
    {
        if (!autoCheckEnabled)
        {
            return false;
        }

        long now = nowEpochSeconds ?? DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        if (lastCheckEpochSeconds <= 0)
        {
            return true;
        }

        long elapsed = now - lastCheckEpochSeconds;
        return elapsed >= AutoCheckCooldownSeconds;
    }

    public static bool IsNewerVersion(string? latestTag, string? currentVersion)
    {
        if (!SemVer.TryParse(latestTag, out SemVer latest) || !SemVer.TryParse(currentVersion, out SemVer current))
        {
            return false;
        }

        return latest > current;
    }

    public static async Task<UpdateCheckResult> CheckForUpdateAsync(
        string? currentVersion = null,
        TimeSpan? timeout = null,
        HttpClient? httpClient = null,
        CancellationToken cancellationToken = default)
    {
        string current = string.IsNullOrWhiteSpace(currentVersion) ? GetCurrentAppVersion() : currentVersion;
        TimeSpan effectiveTimeout = timeout ?? StartupCheckTimeout;
        HttpClient client = httpClient ?? SharedHttpClient;

        using var timeoutCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        timeoutCts.CancelAfter(effectiveTimeout);

        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, LatestReleaseApiUrl);
            request.Headers.UserAgent.ParseAdd($"{RepoName}/{current}");
            request.Headers.Accept.ParseAdd("application/vnd.github+json");

            using HttpResponseMessage response = await client.SendAsync(
                request,
                HttpCompletionOption.ResponseContentRead,
                timeoutCts.Token).ConfigureAwait(false);

            if (!response.IsSuccessStatusCode)
            {
                return new UpdateCheckResult(
                    UpdateCheckStatus.Failed,
                    current,
                    ErrorMessage: $"HTTP {(int)response.StatusCode}");
            }

            string json = await response.Content.ReadAsStringAsync(timeoutCts.Token).ConfigureAwait(false);
            return ParseLatestReleaseJson(json, current);
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
        {
            return new UpdateCheckResult(UpdateCheckStatus.Failed, current, ErrorMessage: "Request timed out.");
        }
        catch (Exception ex)
        {
            return new UpdateCheckResult(UpdateCheckStatus.Failed, current, ErrorMessage: ex.Message);
        }
    }

    public static UpdateCheckResult ParseLatestReleaseJson(string json, string currentVersion)
    {
        if (string.IsNullOrWhiteSpace(json))
        {
            return new UpdateCheckResult(UpdateCheckStatus.Failed, currentVersion, ErrorMessage: "Empty release payload.");
        }

        try
        {
            using JsonDocument doc = JsonDocument.Parse(json);
            JsonElement root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
            {
                return new UpdateCheckResult(UpdateCheckStatus.Failed, currentVersion, ErrorMessage: "Invalid release JSON.");
            }

            bool isDraft = root.TryGetProperty("draft", out JsonElement draftProp)
                && draftProp.ValueKind == JsonValueKind.True;
            bool isPrerelease = root.TryGetProperty("prerelease", out JsonElement preProp)
                && preProp.ValueKind == JsonValueKind.True;

            if (isDraft || isPrerelease)
            {
                return new UpdateCheckResult(UpdateCheckStatus.UpToDate, currentVersion);
            }

            string? tagName = root.TryGetProperty("tag_name", out JsonElement tagProp) && tagProp.ValueKind == JsonValueKind.String
                ? tagProp.GetString()?.Trim()
                : null;

            if (string.IsNullOrWhiteSpace(tagName) || !SemVer.TryParse(tagName, out SemVer latestVer))
            {
                return new UpdateCheckResult(UpdateCheckStatus.Failed, currentVersion, ErrorMessage: "Missing or invalid tag_name.");
            }

            if (!IsNewerVersion(tagName, currentVersion))
            {
                return new UpdateCheckResult(UpdateCheckStatus.UpToDate, currentVersion);
            }

            string htmlUrl = root.TryGetProperty("html_url", out JsonElement htmlProp) && htmlProp.ValueKind == JsonValueKind.String
                && !string.IsNullOrWhiteSpace(htmlProp.GetString())
                ? htmlProp.GetString()!
                : FallbackUrl;

            string body = root.TryGetProperty("body", out JsonElement bodyProp) && bodyProp.ValueKind == JsonValueKind.String
                ? bodyProp.GetString() ?? string.Empty
                : string.Empty;

            string? exeDownloadUrl = null;
            string? exeDigest = null;
            long? exeSize = null;
            string? checksumDownloadUrl = null;
            int bestChecksumPriority = int.MaxValue;

            if (root.TryGetProperty("assets", out JsonElement assetsProp) && assetsProp.ValueKind == JsonValueKind.Array)
            {
                foreach (JsonElement asset in assetsProp.EnumerateArray())
                {
                    if (asset.ValueKind != JsonValueKind.Object)
                    {
                        continue;
                    }

                    string? name = asset.TryGetProperty("name", out JsonElement nameProp) && nameProp.ValueKind == JsonValueKind.String
                        ? nameProp.GetString()
                        : null;
                    string? downloadUrl = asset.TryGetProperty("browser_download_url", out JsonElement urlProp) && urlProp.ValueKind == JsonValueKind.String
                        ? urlProp.GetString()
                        : null;

                    if (string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(downloadUrl))
                    {
                        continue;
                    }

                    if (string.Equals(name, AssetFileName, StringComparison.OrdinalIgnoreCase))
                    {
                        exeDownloadUrl = downloadUrl;
                        if (asset.TryGetProperty("digest", out JsonElement digestProp) && digestProp.ValueKind == JsonValueKind.String)
                        {
                            exeDigest = digestProp.GetString();
                        }

                        if (asset.TryGetProperty("size", out JsonElement sizeProp) && sizeProp.TryGetInt64(out long sz) && sz > 0)
                        {
                            exeSize = sz;
                        }
                    }
                    else
                    {
                        for (int i = 0; i < ChecksumAssetCandidates.Length; i++)
                        {
                            if (i < bestChecksumPriority
                                && string.Equals(name, ChecksumAssetCandidates[i], StringComparison.OrdinalIgnoreCase))
                            {
                                checksumDownloadUrl = downloadUrl;
                                bestChecksumPriority = i;
                                break;
                            }
                        }
                    }
                }
            }

            if (string.IsNullOrWhiteSpace(exeDownloadUrl))
            {
                return new UpdateCheckResult(UpdateCheckStatus.Failed, currentVersion, ErrorMessage: $"Asset '{AssetFileName}' not found.");
            }

            var release = new UpdateReleaseInfo(
                TagName: tagName,
                Version: latestVer.ToString(),
                DownloadUrl: exeDownloadUrl,
                ChecksumUrl: checksumDownloadUrl,
                AssetSha256Digest: exeDigest,
                ReleasePageUrl: htmlUrl,
                AssetSizeBytes: exeSize,
                ReleaseNotes: body);

            return new UpdateCheckResult(UpdateCheckStatus.UpdateAvailable, currentVersion, Release: release);
        }
        catch (Exception ex)
        {
            return new UpdateCheckResult(UpdateCheckStatus.Failed, currentVersion, ErrorMessage: ex.Message);
        }
    }

    public static bool TryParseAssetDigest(string? digest, out string sha256Hex)
    {
        sha256Hex = string.Empty;
        if (string.IsNullOrWhiteSpace(digest))
        {
            return false;
        }

        string trimmed = digest.Trim();
        const string prefix = "sha256:";
        if (!trimmed.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        string candidate = trimmed[prefix.Length..].Trim();
        if (!IsValidSha256Hex(candidate))
        {
            return false;
        }

        sha256Hex = candidate.ToLowerInvariant();
        return true;
    }

    public static bool TryParseSha256FromChecksumText(string? checksumContent, string targetFileName, out string sha256Hex)
    {
        sha256Hex = string.Empty;
        if (string.IsNullOrWhiteSpace(checksumContent) || string.IsNullOrWhiteSpace(targetFileName))
        {
            return false;
        }

        string[] lines = checksumContent.Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries);
        var nonCommentLines = new List<string>();

        foreach (string rawLine in lines)
        {
            string line = rawLine.Trim();
            if (line.Length == 0 || line.StartsWith('#'))
            {
                continue;
            }

            nonCommentLines.Add(line);

            // BSD format: SHA256 (Oripix.exe) = <64-hex>
            if (line.StartsWith("SHA256", StringComparison.OrdinalIgnoreCase))
            {
                int openParen = line.IndexOf('(');
                int closeParen = line.IndexOf(')');
                int eqIdx = line.IndexOf('=');
                if (openParen >= 0 && closeParen > openParen && eqIdx > closeParen)
                {
                    string filePart = line[(openParen + 1)..closeParen].Trim();
                    string hashPart = line[(eqIdx + 1)..].Trim();
                    if (IsMatchingAssetName(filePart, targetFileName) && IsValidSha256Hex(hashPart))
                    {
                        sha256Hex = hashPart.ToLowerInvariant();
                        return true;
                    }
                }

                continue;
            }

            // GNU coreutils / shasum format: <64-hex>  Oripix.exe  OR  <64-hex> *Oripix.exe
            int sepIdx = -1;
            for (int i = 0; i < line.Length; i++)
            {
                if (char.IsWhiteSpace(line[i]))
                {
                    sepIdx = i;
                    break;
                }
            }

            if (sepIdx == 64)
            {
                string hashPart = line[..64];
                string filePart = line[64..].Trim().TrimStart('*').Trim();
                if (IsValidSha256Hex(hashPart) && IsMatchingAssetName(filePart, targetFileName))
                {
                    sha256Hex = hashPart.ToLowerInvariant();
                    return true;
                }
            }
        }

        // Single bare hash file (e.g. Oripix.exe.sha256 containing only the 64-hex hash)
        if (nonCommentLines.Count == 1 && IsValidSha256Hex(nonCommentLines[0]))
        {
            sha256Hex = nonCommentLines[0].ToLowerInvariant();
            return true;
        }

        return false;
    }

    public static bool IsValidSha256Hex(string? value)
    {
        if (string.IsNullOrEmpty(value) || value.Length != 64)
        {
            return false;
        }

        foreach (char c in value)
        {
            bool isHex = (c >= '0' && c <= '9')
                || (c >= 'a' && c <= 'f')
                || (c >= 'A' && c <= 'F');
            if (!isHex)
            {
                return false;
            }
        }

        return true;
    }

    private static bool IsMatchingAssetName(string entryName, string targetFileName)
    {
        if (string.IsNullOrWhiteSpace(entryName))
        {
            return false;
        }

        string normalized = entryName.Replace('\\', '/');
        string fileName = Path.GetFileName(normalized);
        return string.Equals(fileName, targetFileName, StringComparison.OrdinalIgnoreCase);
    }

    public static string ComputeFileSha256Hex(string filePath)
    {
        using FileStream stream = new(filePath, FileMode.Open, FileAccess.Read, FileShare.Read);
        byte[] hash = SHA256.HashData(stream);
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    public static bool VerifyFileSha256(string filePath, string expectedSha256Hex)
    {
        if (!File.Exists(filePath) || !IsValidSha256Hex(expectedSha256Hex))
        {
            return false;
        }

        string actual = ComputeFileSha256Hex(filePath);
        return string.Equals(actual, expectedSha256Hex.Trim(), StringComparison.OrdinalIgnoreCase);
    }

    public static (bool Success, bool RolledBack, string? ErrorMessage) ReplaceExecutableWithRollback(
        string currentExePath,
        string stagedPartPath,
        Action<string, string>? moveFile = null)
    {
        Action<string, string> mover = moveFile ?? ((src, dst) => File.Move(src, dst, overwrite: false));
        string oldPath = currentExePath + ".old";

        try
        {
            if (File.Exists(oldPath))
            {
                File.Delete(oldPath);
            }
        }
        catch (Exception ex)
        {
            return (false, false, $"Failed to clear previous backup: {ex.Message}");
        }

        bool movedCurrentToOld = false;
        try
        {
            mover(currentExePath, oldPath);
            movedCurrentToOld = true;

            mover(stagedPartPath, currentExePath);
            return (true, false, null);
        }
        catch (Exception ex)
        {
            bool rolledBack = false;
            if (movedCurrentToOld && File.Exists(oldPath) && !File.Exists(currentExePath))
            {
                try
                {
                    File.Move(oldPath, currentExePath, overwrite: false);
                    rolledBack = true;
                }
                catch
                {
                    rolledBack = false;
                }
            }

            TryDeleteFile(stagedPartPath);
            return (false, rolledBack, ex.Message);
        }
    }

    public static async Task<UpdateApplyResult> ApplySelfUpdateAsync(
        UpdateReleaseInfo release,
        string? currentExecutablePath = null,
        IProgress<UpdateProgress>? progress = null,
        HttpClient? httpClient = null,
        bool launchNewProcess = true,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(release);

        string? exePath = string.IsNullOrWhiteSpace(currentExecutablePath)
            ? Environment.ProcessPath
            : currentExecutablePath;

        if (string.IsNullOrWhiteSpace(exePath)
            || !File.Exists(exePath)
            || !exePath.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
        {
            return new UpdateApplyResult(
                UpdateApplyOutcome.InvalidExecutablePath,
                FallbackUrl,
                "Current executable path is unavailable.");
        }

        // Guard against running via dotnet.exe host during development.
        if (string.Equals(Path.GetFileName(exePath), "dotnet.exe", StringComparison.OrdinalIgnoreCase))
        {
            return new UpdateApplyResult(
                UpdateApplyOutcome.InvalidExecutablePath,
                FallbackUrl,
                "Self-update is only supported for standalone Oripix.exe.");
        }

        string partPath = exePath + ".part";
        HttpClient client = httpClient ?? SharedHttpClient;
        string currentVersion = GetCurrentAppVersion();

        progress?.Report(new UpdateProgress(UpdateStage.Preparing, 0, release.AssetSizeBytes));

        // Probe directory write access early by creating/truncating the .part file.
        try
        {
            TryDeleteFile(partPath);
            using (FileStream probe = new(partPath, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                // Write access verified.
            }
        }
        catch (UnauthorizedAccessException ex)
        {
            return new UpdateApplyResult(UpdateApplyOutcome.PermissionDenied, FallbackUrl, ex.Message);
        }
        catch (IOException ex)
        {
            return new UpdateApplyResult(UpdateApplyOutcome.PermissionDenied, FallbackUrl, ex.Message);
        }

        try
        {
            // Step 1: Resolve expected SHA-256 hash (checksum file first, then GitHub API asset digest).
            string? expectedSha256 = null;
            if (!string.IsNullOrWhiteSpace(release.ChecksumUrl))
            {
                progress?.Report(new UpdateProgress(UpdateStage.DownloadingChecksum, 0, null));
                using var csCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                csCts.CancelAfter(ManualCheckTimeout);

                using var csReq = new HttpRequestMessage(HttpMethod.Get, release.ChecksumUrl);
                csReq.Headers.UserAgent.ParseAdd($"{RepoName}/{currentVersion}");

                using HttpResponseMessage csRes = await client.SendAsync(
                    csReq,
                    HttpCompletionOption.ResponseContentRead,
                    csCts.Token).ConfigureAwait(false);

                if (csRes.IsSuccessStatusCode)
                {
                    string csText = await csRes.Content.ReadAsStringAsync(csCts.Token).ConfigureAwait(false);
                    if (TryParseSha256FromChecksumText(csText, AssetFileName, out string parsedHash))
                    {
                        expectedSha256 = parsedHash;
                    }
                }
            }

            if (string.IsNullOrWhiteSpace(expectedSha256)
                && TryParseAssetDigest(release.AssetSha256Digest, out string digestHash))
            {
                expectedSha256 = digestHash;
            }

            if (string.IsNullOrWhiteSpace(expectedSha256))
            {
                TryDeleteFile(partPath);
                return new UpdateApplyResult(
                    UpdateApplyOutcome.ChecksumMissing,
                    FallbackUrl,
                    "SHA-256 checksum is missing or invalid.");
            }

            // Step 2: Stream package into .part in the same directory.
            progress?.Report(new UpdateProgress(UpdateStage.DownloadingPackage, 0, release.AssetSizeBytes));
            using (var dlCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken))
            {
                dlCts.CancelAfter(DownloadTimeout);

                using var dlReq = new HttpRequestMessage(HttpMethod.Get, release.DownloadUrl);
                dlReq.Headers.UserAgent.ParseAdd($"{RepoName}/{currentVersion}");

                using HttpResponseMessage dlRes = await client.SendAsync(
                    dlReq,
                    HttpCompletionOption.ResponseHeadersRead,
                    dlCts.Token).ConfigureAwait(false);

                if (!dlRes.IsSuccessStatusCode)
                {
                    TryDeleteFile(partPath);
                    return new UpdateApplyResult(
                        UpdateApplyOutcome.DownloadFailed,
                        FallbackUrl,
                        $"Download failed with HTTP {(int)dlRes.StatusCode}.");
                }

                long? totalBytes = dlRes.Content.Headers.ContentLength ?? release.AssetSizeBytes;
                await using Stream netStream = await dlRes.Content.ReadAsStreamAsync(dlCts.Token).ConfigureAwait(false);
                await using FileStream fileStream = new(partPath, FileMode.Create, FileAccess.Write, FileShare.None, 81920, useAsync: true);

                byte[] buffer = new byte[81920];
                long received = 0;
                int read;
                while ((read = await netStream.ReadAsync(buffer, dlCts.Token).ConfigureAwait(false)) > 0)
                {
                    await fileStream.WriteAsync(buffer.AsMemory(0, read), dlCts.Token).ConfigureAwait(false);
                    received += read;
                    progress?.Report(new UpdateProgress(UpdateStage.DownloadingPackage, received, totalBytes));
                }

                await fileStream.FlushAsync(dlCts.Token).ConfigureAwait(false);
            }

            // Step 3: Verify SHA-256 exact match.
            progress?.Report(new UpdateProgress(UpdateStage.VerifyingChecksum, 0, null));
            if (!VerifyFileSha256(partPath, expectedSha256))
            {
                TryDeleteFile(partPath);
                return new UpdateApplyResult(
                    UpdateApplyOutcome.ChecksumMismatch,
                    FallbackUrl,
                    "Downloaded file failed SHA-256 verification.");
            }

            // Step 4: Replace current exe -> .old, .part -> current exe (with rollback).
            progress?.Report(new UpdateProgress(UpdateStage.ReplacingExecutable, 0, null));
            var (replaced, rolledBack, replaceError) = ReplaceExecutableWithRollback(exePath, partPath);
            if (!replaced)
            {
                return new UpdateApplyResult(
                    UpdateApplyOutcome.ReplaceFailed,
                    FallbackUrl,
                    replaceError,
                    RolledBack: rolledBack);
            }

            // Step 5: Launch updated executable.
            if (launchNewProcess)
            {
                progress?.Report(new UpdateProgress(UpdateStage.Launching, 0, null));
                try
                {
                    var psi = new ProcessStartInfo(exePath)
                    {
                        UseShellExecute = true,
                        WorkingDirectory = Path.GetDirectoryName(exePath) ?? string.Empty,
                    };
                    Process.Start(psi);
                }
                catch (Exception ex)
                {
                    bool launchRolledBack = false;
                    string oldPath = exePath + ".old";
                    if (File.Exists(oldPath))
                    {
                        try
                        {
                            TryDeleteFile(exePath);
                            File.Move(oldPath, exePath, overwrite: false);
                            launchRolledBack = true;
                        }
                        catch
                        {
                            launchRolledBack = false;
                        }
                    }

                    return new UpdateApplyResult(
                        UpdateApplyOutcome.LaunchFailed,
                        FallbackUrl,
                        ex.Message,
                        RolledBack: launchRolledBack);
                }
            }

            return new UpdateApplyResult(UpdateApplyOutcome.Succeeded, FallbackUrl);
        }
        catch (OperationCanceledException)
        {
            TryDeleteFile(partPath);
            return new UpdateApplyResult(UpdateApplyOutcome.Cancelled, FallbackUrl, "Update cancelled.");
        }
        catch (UnauthorizedAccessException ex)
        {
            TryDeleteFile(partPath);
            return new UpdateApplyResult(UpdateApplyOutcome.PermissionDenied, FallbackUrl, ex.Message);
        }
        catch (Exception ex)
        {
            TryDeleteFile(partPath);
            return new UpdateApplyResult(UpdateApplyOutcome.DownloadFailed, FallbackUrl, ex.Message);
        }
    }

    public static bool OpenFallbackPage(string? url = null)
    {
        string target = string.IsNullOrWhiteSpace(url) ? FallbackUrl : url.Trim();
        if (!Uri.TryCreate(target, UriKind.Absolute, out Uri? uri)
            || !string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase))
        {
            target = FallbackUrl;
        }

        try
        {
            Process.Start(new ProcessStartInfo(target) { UseShellExecute = true });
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static void TryDeleteFile(string path)
    {
        try
        {
            if (File.Exists(path))
            {
                File.Delete(path);
            }
        }
        catch
        {
            // Best-effort cleanup.
        }
    }
}
