# SigmaOS-swaplabel

swaplabel(8)-compatible swap area label/UUID display and modification

**Status:** stable · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-swaplabel`, `swaplabel`, `swap-label`
- **Depends on:** none declared

## Overview

`swaplabel(8)`-compatible utility for SigmaOS — display or change the
label or UUID of a swap area.

Faithful Rust port of util-linux 2.41.3 `disk-utils/swaplabel.c`:

- Device probing via libblkid's `blkid_new_probe_from_filename` /
  `blkid_do_safeprobe` / `blkid_probe_lookup_value` through `dlopen` FFI,
  restricted to the `swap` superblock type with LABEL|UUID|VERSION flags —
  identical probe results by construction.
- UUID parsing via libuuid's `uuid_parse` (same dlopen FFI pattern).
- `change_info` writes raw bytes at the swap header offsets
  (UUID @ 1036, label @ 1052, 16 bytes) with `xstrncpy` truncation
  semantics and the exact warn/warnx diagnostics.
- Permuting `getopt_long` replica (`hVL:U:` + help/version/label/uuid
  longopts, unique-prefix abbreviation, canonical names in
  requires-argument diagnostics).
- All output routed through the real glibc `stdout`/`stderr` FILEs so
  buffering and the `close_stdout` write-error path match the C tool,
  including `/dev/full` behavior.

## Verification

Differential-tested byte-identical (stdout + stderr + exit code, plus
post-write file bytes) against util-linux 2.41.3 `swaplabel` across
~80 invocations covering option parsing, probe failures, UUID/label
mutation on real swap images, truncation warnings, and `/dev/full`.

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-swaplabel)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
