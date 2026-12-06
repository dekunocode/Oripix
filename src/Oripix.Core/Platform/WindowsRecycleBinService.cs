using System.Runtime.InteropServices;

namespace Oripix.Core.Platform;

public sealed partial class WindowsRecycleBinService : IFileRecycleService
{
    private const uint FoDelete = 0x0003;
    private const ushort FofSilent = 0x0004;
    private const ushort FofNoConfirmation = 0x0010;
    private const ushort FofAllowUndo = 0x0040;
    private const ushort FofNoErrorUi = 0x0400;

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct ShFileOpStructW
    {
        public nint Hwnd;
        public uint WFunc;
        public char* PFrom;
        public char* PTo;
        public ushort FFlags;
        public int FAnyOperationsAborted;
        public nint HNameMappings;
        public char* LpszProgressTitle;
    }

    [LibraryImport("shell32.dll", EntryPoint = "SHFileOperationW")]
    private static unsafe partial int SHFileOperationW(ShFileOpStructW* lpFileOp);

    public unsafe void MoveToRecycleBin(string filePath)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            throw new ArgumentException("File path cannot be empty.", nameof(filePath));
        }

        string fullPath = Path.GetFullPath(filePath);
        if (!File.Exists(fullPath))
        {
            throw new FileNotFoundException("File not found for recycle bin backup.", fullPath);
        }

        string doubleNullTerminated = fullPath + "\0\0";
        fixed (char* pFrom = doubleNullTerminated)
        {
            var fileOp = new ShFileOpStructW
            {
                Hwnd = 0,
                WFunc = FoDelete,
                PFrom = pFrom,
                PTo = null,
                FFlags = FofSilent | FofNoConfirmation | FofAllowUndo | FofNoErrorUi,
                FAnyOperationsAborted = 0,
                HNameMappings = 0,
                LpszProgressTitle = null,
            };

            int rc = SHFileOperationW(&fileOp);
            if (rc != 0 || fileOp.FAnyOperationsAborted != 0)
            {
                throw new IOException($"Failed to move '{fullPath}' to Recycle Bin (SHFileOperationW code: 0x{rc:X}).");
            }
        }
    }
}
