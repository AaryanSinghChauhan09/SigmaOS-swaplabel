// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-swaplabel engine — a faithful port of util-linux 2.41.3
//! `disk-utils/swaplabel.c` plus `lib/swapprober.c`.
//!
//! Device probing goes through the same libblkid entry points the C
//! tool calls (`blkid_new_probe_from_filename`, `blkid_do_safeprobe`,
//! `blkid_probe_lookup_value`) via `dlopen`/`dlsym`, and UUID parsing
//! uses libuuid's `uuid_parse` — so probe results and label/UUID
//! rendering stay identical by construction.
//!
//! `unsafe` is used for the dlopen/dlsym FFI — no safe-std equivalent
//! exists.

use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

/// swap header geometry (include/swapheader.h)
pub const SWAP_UUID_OFFSET: u64 = 1024 + 4 + 4 + 4; // offsetof(uuid) = 1036
pub const SWAP_LABEL_OFFSET: u64 = SWAP_UUID_OFFSET + 16; // offsetof(volume_name) = 1052
pub const SWAP_LABEL_LENGTH: usize = 16;
const SWAP_UUID_LENGTH: usize = 16;
const SWAP_VERSION: u32 = 1;

// blkid superblock flags (libblkid/src/blkid.h.in)
const BLKID_SUBLKS_LABEL: i32 = 1 << 1;
const BLKID_SUBLKS_UUID: i32 = 1 << 3;
const BLKID_SUBLKS_VERSION: i32 = 1 << 8;
const BLKID_FLTR_ONLYIN: i32 = 2;

type BlkidProbe = *mut libc::c_void;

struct Blkid {
    // dlopen handle kept for process lifetime.
    _lib: usize,
    new_probe_from_filename: unsafe extern "C" fn(*const libc::c_char) -> BlkidProbe,
    free_probe: unsafe extern "C" fn(BlkidProbe),
    enable_superblocks: unsafe extern "C" fn(BlkidProbe, libc::c_int) -> libc::c_int,
    set_superblocks_flags: unsafe extern "C" fn(BlkidProbe, libc::c_int) -> libc::c_int,
    filter_superblocks_type:
        unsafe extern "C" fn(BlkidProbe, libc::c_int, *mut *mut libc::c_char) -> libc::c_int,
    do_safeprobe: unsafe extern "C" fn(BlkidProbe) -> libc::c_int,
    lookup_value: unsafe extern "C" fn(
        BlkidProbe,
        *const libc::c_char,
        *mut *const libc::c_char,
        *mut usize,
    ) -> libc::c_int,
}

#[allow(clippy::missing_transmute_annotations)]
fn blkid() -> Option<&'static Blkid> {
    static BLKID: OnceLock<Option<Blkid>> = OnceLock::new();
    BLKID
        .get_or_init(|| unsafe {
            let libname = CString::new("libblkid.so.1").unwrap();
            let h = libc::dlopen(libname.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if h.is_null() {
                return None;
            }
            macro_rules! sym {
                ($n:literal, $t:ty) => {{
                    let p = libc::dlsym(h, concat!($n, "\0").as_ptr() as *const libc::c_char);
                    if p.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*mut libc::c_void, $t>(p)
                }};
            }
            Some(Blkid {
                _lib: h as usize,
                new_probe_from_filename: sym!("blkid_new_probe_from_filename", _),
                free_probe: sym!("blkid_free_probe", _),
                enable_superblocks: sym!("blkid_probe_enable_superblocks", _),
                set_superblocks_flags: sym!("blkid_probe_set_superblocks_flags", _),
                filter_superblocks_type: sym!("blkid_probe_filter_superblocks_type", _),
                do_safeprobe: sym!("blkid_do_safeprobe", _),
                lookup_value: sym!("blkid_probe_lookup_value", _),
            })
        })
        .as_ref()
}

/// Result of `get_swap_prober()` — a live blkid probe restricted to
/// the "swap" superblock type, or the probe error the caller reports.
pub enum ProbeResult {
    /// rc == 0 — probe usable; LABEL/UUID/VERSION lookups valid.
    Ok(SwapProbe),
    /// rc == -1 — `unable to probe device` (warn, errno attached);
    /// payload is errno captured at the failure site.
    ProbeError(i32),
    /// rc == -2 — `ambiguous probing result; use wipefs(8)` (warnx)
    Ambiguous,
    /// rc ==  1 — `not a valid swap partition` (warnx)
    NotSwap,
    /// rc ==  0 but VERSION != "1" — warnx unsupported version, pr freed
    UnsupportedVersion(String),
    /// libblkid unavailable
    NoLib,
}

pub struct SwapProbe {
    pr: BlkidProbe,
}

impl Drop for SwapProbe {
    fn drop(&mut self) {
        if let Some(b) = blkid() {
            unsafe { (b.free_probe)(self.pr) };
        }
    }
}

impl SwapProbe {
    /// `blkid_probe_lookup_value(pr, name, &data, NULL)` — returns the
    /// value as a string when present.
    pub fn lookup(&self, name: &str) -> Option<String> {
        let b = blkid()?;
        let cname = CString::new(name).ok()?;
        let mut data: *const libc::c_char = std::ptr::null();
        let rc =
            unsafe { (b.lookup_value)(self.pr, cname.as_ptr(), &mut data, std::ptr::null_mut()) };
        if rc != 0 || data.is_null() {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(data) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

/// Faithful port of `get_swap_prober()` (lib/swapprober.c).
pub fn get_swap_prober(devname: &[u8]) -> ProbeResult {
    let Some(b) = blkid() else {
        return ProbeResult::NoLib;
    };
    let Ok(cname) = CString::new(devname) else {
        return ProbeResult::ProbeError(0);
    };
    let pr = unsafe { (b.new_probe_from_filename)(cname.as_ptr()) };
    if pr.is_null() {
        return ProbeResult::ProbeError(errno_now());
    }
    unsafe {
        (b.enable_superblocks)(pr, 1);
        (b.set_superblocks_flags)(
            pr,
            BLKID_SUBLKS_LABEL | BLKID_SUBLKS_UUID | BLKID_SUBLKS_VERSION,
        );
        // 'static lifetime like the C string literal — into_raw leaks
        // the 5-byte CString once per process.
        let s = CString::new("swap").unwrap().into_raw();
        let mut arr: [*mut libc::c_char; 2] = [s, std::ptr::null_mut()];
        (b.filter_superblocks_type)(pr, BLKID_FLTR_ONLYIN, arr.as_mut_ptr());
    }
    let rc = unsafe { (b.do_safeprobe)(pr) };
    match rc {
        -1 => {
            let e = errno_now();
            unsafe { (b.free_probe)(pr) };
            ProbeResult::ProbeError(e)
        }
        -2 => {
            unsafe { (b.free_probe)(pr) };
            ProbeResult::Ambiguous
        }
        1 => {
            unsafe { (b.free_probe)(pr) };
            ProbeResult::NotSwap
        }
        0 => {
            // Only SWAPSPACE2 (version "1") is supported.
            let mut data: *const libc::c_char = std::ptr::null();
            let lname = CString::new("VERSION").unwrap();
            let vrc =
                unsafe { (b.lookup_value)(pr, lname.as_ptr(), &mut data, std::ptr::null_mut()) };
            if vrc == 0 && !data.is_null() {
                let version = unsafe { CStr::from_ptr(data) }
                    .to_string_lossy()
                    .into_owned();
                if version != SWAP_VERSION.to_string() {
                    unsafe { (b.free_probe)(pr) };
                    return ProbeResult::UnsupportedVersion(version);
                }
            }
            ProbeResult::Ok(SwapProbe { pr })
        }
        _ => {
            unsafe { (b.free_probe)(pr) };
            ProbeResult::NotSwap
        }
    }
}

/// `uuid_parse(3)` via dlopen'd libuuid — returns the 16 raw bytes.
pub fn uuid_parse(s: &[u8]) -> Option<[u8; SWAP_UUID_LENGTH]> {
    static ADDR: OnceLock<Option<usize>> = OnceLock::new();
    let addr = ADDR.get_or_init(|| unsafe {
        let lib = CString::new("libuuid.so.1").unwrap();
        let h = libc::dlopen(lib.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if h.is_null() {
            return None;
        }
        let a = libc::dlsym(h, c"uuid_parse".as_ptr());
        if a.is_null() {
            return None;
        }
        Some(a as usize)
    });
    let addr = (*addr)?;
    type FnParse = unsafe extern "C" fn(*const libc::c_char, *mut libc::c_uchar) -> libc::c_int;
    let parse: FnParse = unsafe { std::mem::transmute(addr) };
    let cs = CString::new(s).ok()?;
    let mut out = [0u8; SWAP_UUID_LENGTH];
    let rc = unsafe { parse(cs.as_ptr(), out.as_mut_ptr()) };
    if rc == 0 {
        Some(out)
    } else {
        None
    }
}

/// `err()`/`warn()` errno text — strerror(errno), "Success" for 0.
pub fn errno_str(e: i32) -> String {
    unsafe {
        let p = libc::strerror(e);
        if p.is_null() {
            return format!("Unknown error {}", e);
        }
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

pub fn current_errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// write(2)-all loop for `write_all()` from all-io.h.
/// Returns true on failure.
pub fn write_all(fd: i32, buf: &[u8]) -> bool {
    let mut off = 0usize;
    while off < buf.len() {
        let n = unsafe {
            libc::write(
                fd,
                buf[off..].as_ptr() as *const libc::c_void,
                buf.len() - off,
            )
        };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return true;
        }
        if n == 0 {
            return true;
        }
        off += n as usize;
    }
    false
}

/// `xstrncpy()` port — copy at most n-1 bytes, NUL-pad the rest.
pub fn xstrncpy(dst: &mut [u8], src: &[u8]) {
    let n = dst.len();
    dst.fill(0);
    let take = src.len().min(n.saturating_sub(1));
    dst[..take].copy_from_slice(&src[..take]);
}

/// `close_fd()` from closestream — close and report write errors.
/// Returns true on failure.
pub fn close_fd(fd: i32) -> bool {
    let r = unsafe { libc::close(fd) };
    r != 0
}

/// Path bytes for CString conversion.
pub fn path_bytes(p: &Path) -> Vec<u8> {
    p.as_os_str().as_bytes().to_vec()
}

extern "C" {
    /// The real glibc `stdout`/`stderr` globals (libc crate lacks them).
    static stdout: *mut libc::FILE;
    static stderr: *mut libc::FILE;
}

/// setlocale(LC_ALL, "") like the C main.
pub fn init() {
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
}

/// fputs-style write of a fully formatted line to stdout.
pub fn stdout_write(s: &[u8]) {
    unsafe {
        libc::fwrite(s.as_ptr() as *const libc::c_void, 1, s.len(), stdout);
    }
}

/// fprintf to the real stderr FILE — never panics on /dev/full.
pub fn stderr_write(s: &[u8]) {
    unsafe {
        libc::fwrite(s.as_ptr() as *const libc::c_void, 1, s.len(), stderr);
    }
}

/// Flush stdout like `close_stdout`: Err(errno) on pending write error.
pub fn flush_stdout() -> Result<(), i32> {
    unsafe {
        libc::fflush(stdout);
        if libc::ferror(stdout) != 0 {
            return Err(errno_now());
        }
    }
    Ok(())
}

fn errno_now() -> i32 {
    unsafe { *libc::__errno_location() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_match_swapheader() {
        assert_eq!(SWAP_UUID_OFFSET, 1036);
        assert_eq!(SWAP_LABEL_OFFSET, 1052);
        assert_eq!(SWAP_LABEL_LENGTH, 16);
    }

    #[test]
    fn xstrncpy_truncates_and_pads() {
        let mut d = [0xFFu8; 16];
        xstrncpy(&mut d, b"short");
        assert_eq!(&d[..6], b"short\0");
        assert!(d[6..].iter().all(|&c| c == 0));
        let mut d2 = [0xFFu8; 16];
        xstrncpy(&mut d2, b"0123456789abcdefg"); // 17 bytes -> 15 + NUL
        assert_eq!(&d2[..15], b"0123456789abcde");
        assert_eq!(d2[15], 0);
    }

    #[test]
    fn errno_str_known() {
        assert_eq!(errno_str(0), "Success");
        assert!(errno_str(libc::ENOENT).contains("No such file"));
    }

    #[test]
    fn uuid_parse_valid_and_invalid() {
        assert!(uuid_parse(b"550e8400-e29b-41d4-a716-446655440000").is_some());
        assert!(uuid_parse(b"550E8400-E29B-41D4-A716-446655440000").is_some());
        assert!(uuid_parse(b"bogus").is_none());
        assert!(uuid_parse(b"550e8400e29b41d4a716446655440000").is_none());
        assert!(uuid_parse(b"").is_none());
    }

    #[test]
    fn probe_nonexistent_is_error() {
        match get_swap_prober(b"/nonexistent-xyz") {
            ProbeResult::ProbeError(_) => {}
            _ => panic!("expected ProbeError"),
        }
    }

    #[test]
    fn probe_non_swap_is_not_swap() {
        match get_swap_prober(b"/dev/null") {
            ProbeResult::ProbeError(_) | ProbeResult::NotSwap => {}
            _ => panic!("expected probe failure"),
        }
    }
}
