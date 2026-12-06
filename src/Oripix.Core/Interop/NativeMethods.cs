using System.Runtime.InteropServices;

namespace Oripix.Core.Interop;

internal static partial class NativeMethods
{
    private const string LibraryName = "oripix_core";

    [LibraryImport(LibraryName, EntryPoint = "oripix_abi_version")]
    internal static partial uint AbiVersion();

    [LibraryImport(LibraryName, EntryPoint = "oripix_capabilities")]
    internal static partial uint Capabilities();

    [LibraryImport(LibraryName, EntryPoint = "oripix_struct_sizes")]
    internal static unsafe partial void StructSizes(nuint* reqSize, nuint* resSize);

    [LibraryImport(LibraryName, EntryPoint = "oripix_decoded_struct_size")]
    internal static partial nuint DecodedStructSize();

    [LibraryImport(LibraryName, EntryPoint = "oripix_compress")]
    internal static unsafe partial int Compress(
        byte* inputPtr,
        nuint inputLen,
        CompressRequestNative* request,
        CompressResultNative* result);

    [LibraryImport(LibraryName, EntryPoint = "oripix_decode_rgba")]
    internal static unsafe partial int DecodeRgba(
        byte* inputPtr,
        nuint inputLen,
        DecodedImageResultNative* result);

    [LibraryImport(LibraryName, EntryPoint = "oripix_free_result")]
    internal static unsafe partial void FreeResult(CompressResultNative* result);

    [LibraryImport(LibraryName, EntryPoint = "oripix_free_decoded")]
    internal static unsafe partial void FreeDecoded(DecodedImageResultNative* result);
}
