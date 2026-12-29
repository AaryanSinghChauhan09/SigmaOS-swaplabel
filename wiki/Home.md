# SigmaOS-swaplabel

swaplabel(8)-compatible swap area label/UUID display and modification via libblkid/libuuid dlopen FFI, swap-header writes at fixed offsets, permuting getopt_long replica, libc-stdio + /dev/full parity (util-linux swaplabel port)

## Overview

`SigmaOS-swaplabel` — swaplabel(8)-compatible swap area label/UUID display and modification via libblkid/libuuid dlopen FFI, swap-header writes at fixed offsets, permuting getopt_long replica, libc-stdio + /dev/full parity (util-linux swaplabel port). It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
