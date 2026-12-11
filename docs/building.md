# Luch for OBS Studio: releases, building and tests

## Releases

Every release (<https://github.com/Luch-stream/luch-obs/releases>) has a Flatpak extension for OBS from Flathub, a
.deb, an .rpm and a tarball for the user's own plugin directory, for x86_64 and aarch64 (the Flatpak x86_64 only:
Flathub has no OBS for aarch64); OBS 30 or newer.
[packaging/INSTALL.md](../packaging/INSTALL.md) says how to install each (in English, Russian and Ukrainian). The release's module
carries its own FFmpeg decoders (H.264, HEVC, AV1 with dav1d, VA-API), so it loads in any distribution's OBS.

A `v*` tag builds them (`.github/workflows/release.yml`), installs each on fresh Ubuntu, Fedora, Arch and ALT and in
OBS's Flatpak and mirrors into it there, then publishes the release; `.forgejo/workflows/release.yml` copies it to
ALS.

## Building

Needs OBS's development files (`libobs-dev` on Debian and Ubuntu, `obs-studio-devel` elsewhere), FFmpeg's
(`libavcodec`, `libavutil`), CMake, a C compiler and Rust (stable). libopus is opened at run time (every OBS has it).

    cmake -S . -B build -DCMAKE_BUILD_TYPE=RelWithDebInfo -DCMAKE_INSTALL_PREFIX=/usr   # /usr at configure time:
    cmake --build build                                                                  # Debian's multiarch libdir
    sudo cmake --install build                                 # or copy luch-receiver.so to ~/.config/obs-studio/plugins/luch-receiver/bin/64bit/
                                                     # and data/ to ~/.config/obs-studio/plugins/luch-receiver/data/

Flatpak: [flatpak/](../flatpak/README.md) has the extension's skeleton (`com.obsproject.Studio.Plugin.LuchReceiver`).

## Tests

    cargo test --manifest-path core/Cargo.toml        # the core, end to end through its C ABI
    cmake -S . -B build -DLUCH_SMOKE=ON && cmake --build build
    cargo build --manifest-path core/Cargo.toml --example sender
    xvfb-run -a build/luch-receiver-smoke build/luch-receiver.so data core/target/debug/examples/sender \
      core/tests/fixtures/testsrc-320x240.h264        # the plugin in a real, headless libobs

- `core/tests/e2e.rs`: a sender made of luchd's parts (luch-recv's `testing`) pairs with the code the core shows,
  mirrors a real H.264 stream with Opus sound, comes back paired without a code; the timestamps are OBS's clock at the
  sender's spacing, nothing is called after stop, a decoder waiting for a key frame has one asked for, and two
  sources are two receivers.
- `tests/smoke/smoke.c`: libobs started headless (Xvfb, Mesa), the module loaded, the source put on the output; a
  sender (`core/examples/sender.rs`) pairs and mirrors; it passes once the source is the stream's size and the mixer
  has the tone.
- `core/examples/serve.rs` runs the core alone, for checks with real senders: luchd's own pairing check
  (`LUCH_TV=127.0.0.1:47802 LUCH_TV_CODE=<code file> cargo test -p luchd -- --ignored real_receiver` in luch-linux)
  passes against it. This one is by hand: it needs luch-linux checked out.

CI (`.github/workflows/ci.yml`) runs the core's tests and the smoke test on Ubuntu 24.04 (OBS 30) and keeps the built
plugin as an artifact.

The test picture (`core/tests/fixtures/testsrc-320x240.h264`, 60 frames, an IDR every 30, delimiters in) was made with

    ffmpeg -f lavfi -i testsrc=size=320x240:rate=30 -frames:v 60 -pix_fmt yuv420p -c:v libx264 -preset ultrafast \
      -tune zerolatency -profile:v baseline -g 30 -bf 0 -x264-params aud=1 -bsf:v h264_mp4toannexb -f h264 OUT
