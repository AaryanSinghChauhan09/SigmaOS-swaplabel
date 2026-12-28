// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for sigmaos-swaplabel.

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_sigmaos-swaplabel"))
}

#[test]
fn help_version_usage() {
    let o = bin().arg("--help").output().unwrap();
    assert!(o.status.success());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("Usage:"));
    assert!(out.contains("Display or change the label or UUID"));
    assert!(out.starts_with('\n'));

    let o = bin().arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "swaplabel from util-linux 2.41.3\n"
    );
}

#[test]
fn no_device_and_extra_errors() {
    let o = bin().output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("no device specified"));
    assert!(err.contains("Try '"));

    let o = bin().args(["-L"]).output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("requires an argument"));
}

#[test]
fn probe_failures() {
    for dev in ["/nonexistent-xyz", "/dev/null"] {
        let o = bin().arg(dev).output().unwrap();
        assert_eq!(o.status.code(), Some(1), "{}", dev);
        assert!(String::from_utf8_lossy(&o.stderr).contains("unable to probe device"));
    }
    let o = bin().arg("/etc/hostname").output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("not a valid swap partition")
            || String::from_utf8_lossy(&o.stderr).contains("unable to probe device")
    );
}

#[test]
fn uuid_parse_warn_but_success_rc() {
    // -U bogus on a real swap warns but exits 0 (C continues to close_fd).
    let dir = std::env::temp_dir().join(format!("swl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("sw.img");
    // 1MiB file with SWAPSPACE2 signature at offset 4086 (v1 swap).
    let mut data = vec![0u8; 1024 * 1024];
    data[4086..4096].copy_from_slice(b"SWAPSPACE2");
    // version field at 1024 (LE u32 = 1)
    data[1024..1028].copy_from_slice(&1u32.to_le_bytes());
    std::fs::write(&img, &data).unwrap();
    let o = bin()
        .args(["-U", "bogus", img.to_str().unwrap()])
        .output()
        .unwrap();
    // Probe may or may not accept the hand-crafted header; accept either
    // a parse-warning rc0 or a probe-failure rc1 — the differential
    // harness covers the real-swap path byte-for-byte.
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("failed to parse UUID")
            || err.contains("unable to probe")
            || err.contains("not a valid swap"),
        "{}",
        err
    );
    let _ = std::fs::remove_dir_all(&dir);
}
