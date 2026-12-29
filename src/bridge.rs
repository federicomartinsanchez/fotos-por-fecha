//! Synchronous C ABI for the SwiftUI client. See macos/Bridge.h for lifetimes.
use crate::{Month, Plan};
use std::{
    ffi::{CStr, CString, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::null_mut,
};
type Context = *mut c_void;
type Progress = extern "C" fn(Context, usize, usize) -> u8;
type Failure = extern "C" fn(Context, *const c_char);
type Visit = extern "C" fn(Context, usize, *const c_char, *const c_char, u8, u8, *const c_char);
fn string(s: &str) -> CString {
    CString::new(s.replace('\0', "�")).unwrap()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fp_scan(
    path: *const c_char,
    ctx: Context,
    progress: Progress,
    error: Failure,
) -> *mut Plan {
    let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
    match Plan::scan(Path::new(OsStr::from_bytes(bytes)), |n, m| {
        progress(ctx, n, m) != 0
    }) {
        Ok(plan) => Box::into_raw(Box::new(plan)),
        Err(e) => {
            error(ctx, string(&e.to_string()).as_ptr());
            null_mut()
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fp_assign(p: *mut Plan, indices: *const usize, n: usize, y: u16, m: u16) {
    if n == 0 {
        return;
    }
    if let Some(month) = Month::new(y, m) {
        unsafe { (&mut *p).set_month(std::slice::from_raw_parts(indices, n), month) }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fp_move(
    p: *mut Plan,
    images: u8,
    videos: u8,
    ctx: Context,
    progress: Progress,
) {
    unsafe { &mut *p }.apply_matching(
        |row| {
            if row.is_video() {
                videos != 0
            } else {
                images != 0
            }
        },
        |n, m| progress(ctx, n, m) != 0,
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fp_rows(p: *const Plan, ctx: Context, visit: Visit) {
    for (i, r) in unsafe { &*p }.rows().iter().enumerate() {
        let src = string(&r.source.to_string_lossy());
        let target = string(
            &r.target
                .as_deref()
                .unwrap_or(Path::new(""))
                .to_string_lossy(),
        );
        let note = string(&r.note);
        visit(
            ctx,
            i,
            src.as_ptr(),
            target.as_ptr(),
            r.state as u8,
            u8::from(r.is_video()),
            note.as_ptr(),
        )
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fp_free(p: *mut Plan) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) })
    }
}
