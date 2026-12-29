//! EXIF and IPTC refer to the local calendar at capture. Never convert to UTC.
use crate::Month;
use std::{
    ffi::{c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::null,
};

pub(crate) fn parse(s: &str) -> Option<Month> {
    let b = s.trim().as_bytes();
    let (year, month, day) = match b {
        [_, _, _, _, sep @ (b':' | b'-'), _, _, sep2, _, _, rest @ ..]
            if sep == sep2 && (rest.is_empty() || matches!(rest[0], b' ' | b'T')) =>
        {
            (&b[..4], &b[5..7], &b[8..10])
        }
        [_, _, _, _, _, _, _, _] => (&b[..4], &b[4..6], &b[6..8]),
        _ => return None,
    };
    let number = |bytes: &[u8]| -> Option<u16> {
        if !bytes.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(bytes).ok()?.parse().ok()
    };
    let (y, m, d) = (number(year)?, number(month)?, number(day)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if d == 0 || d > last {
        return None;
    }
    Month::new(y, m)
}

type Ref = *const c_void;
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(
        alloc: Ref,
        path: *const u8,
        len: isize,
        is_dir: u8,
    ) -> Ref;
    fn CFRelease(obj: Ref);
    fn CFStringCreateMutable(alloc: Ref, max_len: isize) -> Ref;
    fn CFStringAppendCString(s: Ref, bytes: *const c_char, encoding: u32);
    fn CFStringNormalize(s: Ref, form: isize);
    fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
    fn CFGetTypeID(obj: Ref) -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFStringGetCString(s: Ref, buf: *mut c_char, len: isize, encoding: u32) -> u8;
}
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithURL(url: Ref, options: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(src: Ref, index: usize, options: Ref) -> Ref;
    static kCGImagePropertyExifDictionary: Ref;
    static kCGImagePropertyExifDateTimeOriginal: Ref;
    static kCGImagePropertyIPTCDictionary: Ref;
    static kCGImagePropertyIPTCDateCreated: Ref;
}

// Only wrap Create/Copy results. Borrowed keys and values live with the dictionary.
struct Owned(Ref);
impl Owned {
    fn new(p: Ref) -> Result<Self, &'static str> {
        if p.is_null() {
            Err("No se pudo leer la imagen o el formato no es compatible.")
        } else {
            Ok(Self(p))
        }
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

pub(crate) fn composed_path(path: &Path) -> Option<std::path::PathBuf> {
    use std::ffi::{CStr, CString};
    const UTF8: u32 = 0x08000100;
    const FORM_C: isize = 2;
    let bytes = CString::new(path.to_str()?).ok()?;
    let mut buffer = vec![0i8; bytes.as_bytes().len() * 3 + 1];
    unsafe {
        let s = Owned::new(CFStringCreateMutable(null(), 0)).ok()?;
        CFStringAppendCString(s.0, bytes.as_ptr(), UTF8);
        CFStringNormalize(s.0, FORM_C);
        if CFStringGetCString(s.0, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) == 0 {
            return None;
        }
        Some(CStr::from_ptr(buffer.as_ptr()).to_str().ok()?.into())
    }
}

pub(crate) fn read(path: &Path) -> Result<Option<(Month, &'static str)>, &'static str> {
    let bytes = path.as_os_str().as_bytes();
    // ImageIO reads the property dictionaries without rendering the photo.
    unsafe {
        let url = Owned::new(CFURLCreateFromFileSystemRepresentation(
            null(),
            bytes.as_ptr(),
            bytes.len() as isize,
            0,
        ))?;
        let source = Owned::new(CGImageSourceCreateWithURL(url.0, null()))?;
        let properties = Owned::new(CGImageSourceCopyPropertiesAtIndex(source.0, 0, null()))?;
        for (group, key, label) in [
            (
                kCGImagePropertyExifDictionary,
                kCGImagePropertyExifDateTimeOriginal,
                "EXIF",
            ),
            (
                kCGImagePropertyIPTCDictionary,
                kCGImagePropertyIPTCDateCreated,
                "IPTC",
            ),
        ] {
            let dict = CFDictionaryGetValue(properties.0, group);
            if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
                continue;
            }
            let value = CFDictionaryGetValue(dict, key);
            if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() {
                continue;
            }
            let mut buf = [0i8; 128];
            if CFStringGetCString(value, buf.as_mut_ptr(), 128, 0x08000100) != 0 {
                let s = std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy();
                if let Some(date) = parse(&s) {
                    return Ok(Some((date, label)));
                }
            }
        }
        Ok(None)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar() {
        assert_eq!(parse("2024:03:01 00:01:00+14:00"), Month::new(2024, 3));
        assert_eq!(parse("2024-12-31T23:59:59-08:00"), Month::new(2024, 12));
        assert_eq!(parse("20000229"), Month::new(2000, 2));
        for s in [
            "19000229",
            "2023:02:29",
            "2024:04:31",
            "20240100",
            "00000000",
            "2024:13:01",
            "2024:00:31",
            "2024:01-01",
            "💡",
        ] {
            assert_eq!(parse(s), None, "{s}")
        }
    }
}
