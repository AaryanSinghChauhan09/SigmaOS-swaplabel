// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-swaplabel — faithful port of util-linux 2.41.3
//! `disk-utils/swaplabel.c`.

use sigmaos_swaplabel as sl;
use std::env;
use std::os::unix::ffi::OsStrExt;
use std::process::exit;
use std::sync::OnceLock;

static ARGV0: OnceLock<String> = OnceLock::new();

fn argv0_raw() -> &'static str {
    ARGV0.get().map(|s| s.as_str()).unwrap_or("swaplabel")
}

/// `program_invocation_short_name` — basename of argv[0].
fn prog() -> String {
    std::path::Path::new(argv0_raw())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| argv0_raw().to_string())
}

fn stderr_line(s: &str) {
    sl::stderr_write(format!("{}\n", s).as_bytes());
}

/// warnx(): `prog: msg` on stderr (no errno).
fn warnx(msg: &str) {
    stderr_line(&format!("{}: {}", argv0_raw(), msg));
}

/// warn() with an explicit errno captured earlier.
fn warn_at(msg: &str, e: i32) {
    stderr_line(&format!("{}: {}: {}", argv0_raw(), msg, sl::errno_str(e)));
}

/// warn(): `prog: msg: strerror(errno)` using current errno.
fn warn_now(msg: &str) {
    warn_at(msg, sl::current_errno());
}

/// warnx + errtryhelp (EXIT_FAILURE).
fn warnx_tryhelp(msg: &str) -> ! {
    warnx(msg);
    stderr_line(&format!("Try '{} --help' for more information.", prog()));
    exit(1);
}

/// close_stdout_atexit equivalent — shared by usage/version/main exit.
fn finish(rc: i32) -> ! {
    if let Err(e) = sl::flush_stdout() {
        stderr_line(&format!("{}: write error: {}", prog(), sl::errno_str(e)));
        exit(1);
    }
    exit(rc);
}

fn usage() -> ! {
    let mut out = String::new();
    out.push_str("\nUsage:\n");
    out.push_str(&format!(" {} [options] <device>\n", prog()));
    out.push_str("\nDisplay or change the label or UUID of a swap area.\n\n");
    out.push_str("Options:\n");
    out.push_str(" -L, --label <label> specify a new label\n");
    out.push_str(" -U, --uuid <uuid>   specify a new uuid\n\n");
    out.push_str(" -h, --help          display this help\n");
    out.push_str(" -V, --version       display version\n\n");
    out.push_str("For more details see swaplabel(8).\n");
    sl::stdout_write(out.as_bytes());
    finish(0);
}

fn version() -> ! {
    sl::stdout_write(b"swaplabel from util-linux 2.41.3\n");
    finish(0);
}

struct Opts {
    label: Option<Vec<u8>>,
    uuid: Option<Vec<u8>>,
    /// index of first operand in original argv order
    first_operand: Option<usize>,
    /// whether any operand exists
    has_operand: bool,
}

/// getopt_long replica: optstring "hVL:U:", longopts in declaration
/// order [help, version, label, uuid]. glibc-permuting.
fn getopt(args: &[Vec<u8>]) -> Opts {
    const LONGOPTS: &[(&str, bool, u8)] = &[
        ("help", false, b'h'),
        ("version", false, b'V'),
        ("label", true, b'L'),
        ("uuid", true, b'U'),
    ];
    let mut o = Opts {
        label: None,
        uuid: None,
        first_operand: None,
        has_operand: false,
    };
    let mut i = 0usize;
    let mut end_of_opts = false;
    while i < args.len() {
        let a = &args[i];
        if end_of_opts {
            if !o.has_operand {
                o.has_operand = true;
                o.first_operand = Some(i);
            }
            i += 1;
            continue;
        }
        if a.len() >= 2 && a[0] == b'-' && a[1] == b'-' {
            let body = &a[2..];
            if body.is_empty() {
                end_of_opts = true;
                i += 1;
                continue;
            }
            let (name, attached) = match body.iter().position(|&c| c == b'=') {
                Some(p) => (&body[..p], Some(body[p + 1..].to_vec())),
                None => (body, None),
            };
            if name.is_empty() {
                // "--=x": empty name — every longopt prefix-matches.
                let mut poss = String::new();
                for (n, _, _) in LONGOPTS {
                    poss.push_str(&format!(" '--{}'", n));
                }
                stderr_line(&format!(
                    "{}: option '--{}' is ambiguous; possibilities:{}",
                    argv0_raw(),
                    String::from_utf8_lossy(body),
                    poss
                ));
                stderr_line(&format!("Try '{} --help' for more information.", prog()));
                exit(1);
            }
            let mut matches: Vec<&(&str, bool, u8)> = LONGOPTS
                .iter()
                .filter(|(n, _, _)| n.as_bytes().starts_with(name))
                .collect();
            if matches.iter().any(|(n, _, _)| n.as_bytes() == name) {
                let exact = matches
                    .iter()
                    .find(|(n, _, _)| n.as_bytes() == name)
                    .copied()
                    .unwrap();
                matches.clear();
                matches.push(exact);
            }
            if matches.is_empty() {
                stderr_line(&format!(
                    "{}: unrecognized option '--{}'",
                    argv0_raw(),
                    String::from_utf8_lossy(name)
                ));
                stderr_line(&format!("Try '{} --help' for more information.", prog()));
                exit(1);
            }
            if matches.len() > 1 {
                let mut poss = String::new();
                for (n, _, _) in &matches {
                    poss.push_str(&format!(" '--{}'", n));
                }
                stderr_line(&format!(
                    "{}: option '--{}' is ambiguous; possibilities:{}",
                    argv0_raw(),
                    String::from_utf8_lossy(body),
                    poss
                ));
                stderr_line(&format!("Try '{} --help' for more information.", prog()));
                exit(1);
            }
            let (lname, has_arg, val) = matches[0];
            let arg: Option<Vec<u8>> = if *has_arg {
                match attached {
                    Some(v) => Some(v),
                    None => {
                        i += 1;
                        if i >= args.len() {
                            stderr_line(&format!(
                                "{}: option '--{}' requires an argument",
                                argv0_raw(),
                                lname
                            ));
                            stderr_line(&format!("Try '{} --help' for more information.", prog()));
                            exit(1);
                        }
                        Some(args[i].clone())
                    }
                }
            } else {
                if attached.is_some() {
                    stderr_line(&format!(
                        "{}: option '--{}' doesn't allow an argument",
                        argv0_raw(),
                        lname
                    ));
                    stderr_line(&format!("Try '{} --help' for more information.", prog()));
                    exit(1);
                }
                None
            };
            match val {
                b'h' => usage(),
                b'V' => version(),
                b'L' => o.label = arg,
                b'U' => o.uuid = arg,
                _ => unreachable!(),
            }
            i += 1;
            continue;
        }
        if a.len() > 1 && a[0] == b'-' {
            // short cluster — h/V exit; L:/U: consume rest or next arg.
            let mut j = 1usize;
            while j < a.len() {
                let c = a[j];
                match c {
                    b'h' => usage(),
                    b'V' => version(),
                    b'L' | b'U' => {
                        let val: Vec<u8> = if j + 1 < a.len() {
                            a[j + 1..].to_vec()
                        } else {
                            i += 1;
                            if i >= args.len() {
                                stderr_line(&format!(
                                    "{}: option requires an argument -- '{}'",
                                    argv0_raw(),
                                    c as char
                                ));
                                stderr_line(&format!(
                                    "Try '{} --help' for more information.",
                                    prog()
                                ));
                                exit(1);
                            }
                            args[i].clone()
                        };
                        if c == b'L' {
                            o.label = Some(val);
                        } else {
                            o.uuid = Some(val);
                        }
                        j = a.len();
                    }
                    _ => {
                        let mut s = format!("{}: invalid option -- '", argv0_raw());
                        s.push(c as char);
                        s.push('\'');
                        stderr_line(&s);
                        stderr_line(&format!("Try '{} --help' for more information.", prog()));
                        exit(1);
                    }
                }
                j += 1;
            }
            i += 1;
            continue;
        }
        if !o.has_operand {
            o.has_operand = true;
            o.first_operand = Some(i);
        }
        i += 1;
    }
    o
}

/// `change_info()` from swaplabel.c.
fn change_info(devname: &[u8], label: Option<&[u8]>, uuid: Option<&[u8]>) -> i32 {
    let cdev = match std::ffi::CString::new(devname) {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let fd = unsafe { libc::open(cdev.as_ptr(), libc::O_RDWR) };
    if fd < 0 {
        warn_now(&format!("cannot open {}", String::from_utf8_lossy(devname)));
        return -1;
    }
    let devstr = String::from_utf8_lossy(devname);
    macro_rules! bail {
        () => {{
            unsafe { libc::close(fd) };
            return -1;
        }};
    }
    if let Some(u) = uuid {
        match sl::uuid_parse(u) {
            None => {
                warnx(&format!(
                    "failed to parse UUID: {}",
                    String::from_utf8_lossy(u)
                ));
            }
            Some(bytes) => {
                let off = unsafe { libc::lseek(fd, sl::SWAP_UUID_OFFSET as i64, libc::SEEK_SET) };
                if off != sl::SWAP_UUID_OFFSET as i64 {
                    warn_now(&format!("{}: failed to seek to swap UUID", devstr));
                    bail!();
                }
                if sl::write_all(fd, &bytes) {
                    warn_now(&format!("{}: failed to write UUID", devstr));
                    bail!();
                }
            }
        }
    }
    if let Some(l) = label {
        let off = unsafe { libc::lseek(fd, sl::SWAP_LABEL_OFFSET as i64, libc::SEEK_SET) };
        if off != sl::SWAP_LABEL_OFFSET as i64 {
            warn_now(&format!("{}: failed to seek to swap label ", devstr));
            bail!();
        }
        let mut newlabel = [0u8; sl::SWAP_LABEL_LENGTH];
        sl::xstrncpy(&mut newlabel, l);
        let newlen = newlabel
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(newlabel.len());
        if l.len() > newlen {
            warnx(&format!(
                "label is too long. Truncating it to '{}'",
                String::from_utf8_lossy(&newlabel[..newlen])
            ));
        }
        if sl::write_all(fd, &newlabel) {
            warn_now(&format!("{}: failed to write label", devstr));
            bail!();
        }
    }
    if sl::close_fd(fd) {
        warn_now(&format!("write failed: {}", devstr));
        return -1;
    }
    0
}

fn main() {
    let raw0 = env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "swaplabel".to_string());
    let _ = ARGV0.set(raw0);
    sl::init();

    let args: Vec<Vec<u8>> = env::args_os()
        .skip(1)
        .map(|a| a.as_bytes().to_vec())
        .collect();
    let opts = getopt(&args);

    if !opts.has_operand {
        warnx_tryhelp("no device specified");
    }
    let devname = args[opts.first_operand.unwrap()].clone();

    let rc = match sl::get_swap_prober(&devname) {
        sl::ProbeResult::Ok(pr) => {
            if opts.uuid.is_some() || opts.label.is_some() {
                change_info(&devname, opts.label.as_deref(), opts.uuid.as_deref())
            } else {
                // print_info()
                if let Some(v) = pr.lookup("LABEL") {
                    sl::stdout_write(format!("LABEL: {}\n", v).as_bytes());
                }
                if let Some(v) = pr.lookup("UUID") {
                    sl::stdout_write(format!("UUID:  {}\n", v).as_bytes());
                }
                0
            }
        }
        sl::ProbeResult::ProbeError(e) => {
            warn_at(
                &format!(
                    "{}: unable to probe device",
                    String::from_utf8_lossy(&devname)
                ),
                e,
            );
            -1
        }
        sl::ProbeResult::Ambiguous => {
            warnx(&format!(
                "{}: ambiguous probing result; use wipefs(8)",
                String::from_utf8_lossy(&devname)
            ));
            -1
        }
        sl::ProbeResult::NotSwap => {
            warnx(&format!(
                "{}: not a valid swap partition",
                String::from_utf8_lossy(&devname)
            ));
            -1
        }
        sl::ProbeResult::UnsupportedVersion(v) => {
            warnx(&format!(
                "{}: unsupported swap version '{}'",
                String::from_utf8_lossy(&devname),
                v
            ));
            -1
        }
        sl::ProbeResult::NoLib => -1,
    };

    finish(if rc != 0 { 1 } else { 0 });
}
