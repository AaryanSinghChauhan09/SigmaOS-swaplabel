# STATUS — SigmaOS-SigmaOS-swaplabel

- **State:** implemented, oracle-verified, published.
- **Fidelity:** byte-identical vs util-linux 2.41.3 `swaplabel(8)`
  (stdout/stderr/rc + written bytes) across the differential suite.
- **Tests:** lib unit tests (offsets, xstrncpy, uuid_parse, probe paths)
  + CLI integration tests. `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check` clean.
- **Notes:** probe/write paths verified on real `mkswap`-created swap
  images on regular files; privileged block-device paths share the same
  code path.
