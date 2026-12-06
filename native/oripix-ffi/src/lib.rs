use core::panic::AssertUnwindSafe;
use oripix_core::types::{CompressRequest, CompressResult, DecodedImageResult, StatusCode};
use oripix_core::{
    abi_version, capabilities, compress_image, decode_image_rgba, free_decoded_buffers,
    free_result_buffers, make_error_result,
};

#[unsafe(no_mangle)]
pub extern "C" fn oripix_abi_version() -> u32 {
    abi_version()
}

#[unsafe(no_mangle)]
pub extern "C" fn oripix_capabilities() -> u32 {
    capabilities()
}

/// Writes `sizeof(CompressRequest)` and `sizeof(CompressResult)` for FFI layout assertions.
///
/// # Safety
/// Non-null pointers must be valid and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oripix_struct_sizes(req_size: *mut usize, res_size: *mut usize) {
    if !req_size.is_null() {
        unsafe { *req_size = size_of::<CompressRequest>() };
    }
    if !res_size.is_null() {
        unsafe { *res_size = size_of::<CompressResult>() };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn oripix_decoded_struct_size() -> usize {
    size_of::<DecodedImageResult>()
}

/// Compresses or converts an image buffer using the native engine.
///
/// # Safety
/// `input_ptr` must be valid for `input_len` bytes, and `req` / `out` must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oripix_compress(
    input_ptr: *const u8,
    input_len: usize,
    req: *const CompressRequest,
    out: *mut CompressResult,
) -> i32 {
    if out.is_null() {
        return StatusCode::ErrInvalidArg as i32;
    }

    if input_ptr.is_null() || req.is_null() {
        let res = make_error_result(StatusCode::ErrInvalidArg, "Null input or request pointer");
        let status = res.status;
        unsafe { *out = res };
        return status;
    }

    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let input = unsafe { core::slice::from_raw_parts(input_ptr, input_len) };
        let req_ref = unsafe { &*req };
        compress_image(input, req_ref)
    }));

    let result = match outcome {
        Ok(res) => res,
        Err(_) => make_error_result(StatusCode::ErrInternalPanic, "Rust panic inside oripix_compress"),
    };

    let status = result.status;
    unsafe { *out = result };
    status
}

/// Decodes any supported image format into raw RGBA8 pixels for UI preview.
///
/// # Safety
/// `input_ptr` must be valid for `input_len` bytes, and `out` must be a valid non-null pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oripix_decode_rgba(
    input_ptr: *const u8,
    input_len: usize,
    out: *mut DecodedImageResult,
) -> i32 {
    if out.is_null() {
        return StatusCode::ErrInvalidArg as i32;
    }

    if input_ptr.is_null() {
        let res = DecodedImageResult {
            status: StatusCode::ErrInvalidArg as i32,
            ..DecodedImageResult::default()
        };
        unsafe { *out = res };
        return StatusCode::ErrInvalidArg as i32;
    }

    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let input = unsafe { core::slice::from_raw_parts(input_ptr, input_len) };
        decode_image_rgba(input)
    }));

    let result = match outcome {
        Ok(res) => res,
        Err(_) => DecodedImageResult {
            status: StatusCode::ErrInternalPanic as i32,
            ..DecodedImageResult::default()
        },
    };

    let status = result.status;
    unsafe { *out = result };
    status
}

/// Frees heap buffers allocated inside `CompressResult`.
///
/// # Safety
/// `result` must be null or point to a `CompressResult` populated by `oripix_compress`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oripix_free_result(result: *mut CompressResult) {
    if result.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        free_result_buffers(&mut *result);
    }));
}

/// Frees heap buffers allocated inside `DecodedImageResult`.
///
/// # Safety
/// `result` must be null or point to a `DecodedImageResult` populated by `oripix_decode_rgba`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oripix_free_decoded(result: *mut DecodedImageResult) {
    if result.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        free_decoded_buffers(&mut *result);
    }));
}
