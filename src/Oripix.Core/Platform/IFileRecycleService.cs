namespace Oripix.Core.Platform;

public interface IFileRecycleService
{
    void MoveToRecycleBin(string filePath);
}
