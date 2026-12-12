namespace Oripix.Core.Services;

public static class TempFileCleanupService
{
    public static string GetDefaultTempRoot() =>
        Path.Combine(Path.GetTempPath(), "Oripix");

    public static int CleanupDefaultTempFiles(TimeSpan clipboardMaxAge, TimeSpan clipboardOutMaxAge, DateTime? utcNow = null)
    {
        string root = GetDefaultTempRoot();
        int deleted = 0;
        deleted += CleanupDirectory(Path.Combine(root, "Clipboard"), clipboardMaxAge, utcNow);
        deleted += CleanupDirectory(Path.Combine(root, "ClipboardOut"), clipboardOutMaxAge, utcNow);
        return deleted;
    }

    public static int CleanupDirectory(string directoryPath, TimeSpan maxAge, DateTime? utcNow = null)
    {
        if (string.IsNullOrWhiteSpace(directoryPath) || !Directory.Exists(directoryPath))
        {
            return 0;
        }

        DateTime now = utcNow ?? DateTime.UtcNow;
        DateTime cutoff = maxAge <= TimeSpan.Zero ? DateTime.MaxValue : now - maxAge;
        int deleted = 0;

        try
        {
            foreach (string file in Directory.EnumerateFiles(directoryPath, "*", SearchOption.TopDirectoryOnly))
            {
                try
                {
                    DateTime lastWrite = File.GetLastWriteTimeUtc(file);
                    if (lastWrite <= cutoff)
                    {
                        File.Delete(file);
                        deleted++;
                    }
                }
                catch
                {
                    // Skip locked or inaccessible temp files safely.
                }
            }
        }
        catch
        {
            // Non-fatal directory enumeration failure.
        }

        return deleted;
    }
}
