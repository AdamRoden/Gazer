//! Copy one `GetProcAddress` result into a function pointer.
//!
//! Stream Engine and ViGEm both load this way. `T` must be a pointer-sized `Copy` type.

use std::ffi::{c_void, CString};

pub fn symbol<T: Copy>(module: *mut c_void, name: &str) -> Option<T> {
    let c_name = CString::new(name).ok()?;
    let ptr = proc_address(module, c_name.as_ptr());
    if ptr.is_null() {
        return None;
    }
    assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    let mut out = std::mem::MaybeUninit::<T>::uninit();
    unsafe {
        std::ptr::copy_nonoverlapping(&ptr, out.as_mut_ptr().cast(), 1);
        Some(out.assume_init())
    }
}

#[cfg(windows)]
fn proc_address(module: *mut c_void, name: *const i8) -> *mut c_void {
    unsafe { GetProcAddress(module, name) }
}

#[cfg(not(windows))]
fn proc_address(_module: *mut c_void, _name: *const i8) -> *mut c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
}
