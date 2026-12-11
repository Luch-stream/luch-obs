# Notes for contributors and coding agents

A Luch receiver inside OBS Studio: a C plugin (`src/`) on top of the receiver core (`core/`), a Rust static library
with a C ABI ([`core/include/luch_core.h`](core/include/luch_core.h)): luch-linux's `luch-recv` without GStreamer and
D-Bus. The wire protocol is [PROTOCOL.md](https://github.com/Luch-stream/luch-android/blob/main/PROTOCOL.md) in
luch-android, with its JSON Schemas: a change to the protocol goes there first. User documentation:
https://luch-stream.github.io/ (and `/llms.txt` there); internals: [docs/how-it-works.md](docs/how-it-works.md).

## Build and test

- [docs/building.md](docs/building.md): OBS's and FFmpeg's development files, CMake, a C compiler and Rust;
  `cmake -S . -B build && cmake --build build`.
- Tests: `cargo test --manifest-path core/Cargo.toml` (the core, end to end through its C ABI), `cargo fmt` and
  `cargo clippy -- -D warnings` on the core as CI runs them, and the smoke test (`-DLUCH_SMOKE=ON`).
- Tests first: a failing test that shows the bug or the feature, then the code.

## Things that are easy to get wrong

- A smoke test is not a test with a real sender and OBS on screen: say which one you ran.
- Never put real host names, IP addresses or user names in docs, tests or logs you post.

## Parked work that needs hardware

Some Luch work is parked until someone with the device does it and verifies it live: game consoles as a source on a
receiver (Xbox, PlayStation, Switch), and features built but never checked on real TVs, GPUs and phones. See
https://luch-stream.github.io/integrate/needs-hardware/. Don't start it unless the person you work for has the
device; never claim it works without the live checks listed there.
