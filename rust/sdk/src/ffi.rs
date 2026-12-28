//! C ABI shared by the C++ and .NET clients. See sdks/cpp/include/local_intelligence.h.
use std::ffi::{c_char, c_int, c_void, CStr, CString};

type Listener = extern "C" fn(*const u8, usize, *mut c_void) -> c_int;

/// # Safety
/// request is a NUL-terminated string. output points to a writable pointer.
/// The optional callback and its context must remain valid until return.
#[no_mangle]
pub unsafe extern "C" fn li_execute(
    request: *const c_char,
    listener: Option<Listener>,
    context: *mut c_void,
    output: *mut *mut c_char,
) -> c_int {
    if output.is_null() {
        return 1;
    }
    let result = std::panic::catch_unwind(|| {
        if request.is_null() {
            return Err(super::error("Missing request"));
        }
        let request = unsafe { CStr::from_ptr(request) }
            .to_str()
            .map_err(super::error)?;
        if listener.is_some()
            && !cfg!(any(
                feature = "chat",
                feature = "portable-chat",
                feature = "audio"
            ))
        {
            return Err(super::error("Streaming requires chat or audio support"));
        }
        super::dispatch(request.to_owned(), |delta| match listener {
            Some(callback) => callback(delta.as_ptr(), delta.len(), context) != 0,
            None => true,
        })
    });
    let (status, text) = match result {
        Ok(Ok(response)) => (0, response),
        Ok(Err(error)) => (1, error.to_string()),
        Err(_) => (1, "Local Intelligence runtime panic".to_owned()),
    };
    // JSON escapes NULs, but a third-party error message might contain one.
    let text = CString::new(text).unwrap_or_else(|_| c"Invalid native error message".into());
    unsafe { *output = text.into_raw() };
    status
}

/// # Safety
/// Pass null or an outstanding unmodified result from li_execute exactly once.
#[no_mangle]
pub unsafe extern "C" fn li_free(output: *mut c_char) {
    if !output.is_null() {
        drop(unsafe { CString::from_raw(output) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn rejects_bad_input_and_releases_both_kinds_of_result() {
        for (request, expected) in [(c"\xff", 1), (c"{}", 1), (c"{\"op\":\"device\"}", 0)] {
            let mut out = null_mut();
            unsafe {
                assert_eq!(
                    li_execute(request.as_ptr(), None, null_mut(), &mut out),
                    expected
                );
                assert!(!CStr::from_ptr(out).to_bytes().is_empty());
                li_free(out);
            }
        }
        unsafe { li_free(null_mut()) };
    }
}
