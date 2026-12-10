# Luch for OBS Studio

An OBS Studio source that is a [Luch](https://github.com/Luch-stream/luch-linux) receiver: add a **Luch Receiver**
source and it appears on the home network like a Luch TV ("OBS: <source name> · Luch"). Any Luch sender (the Android
phone, a Mac, Windows, Linux's `luchd`, the browser extension) mirrors its screen to it, and its picture and sound
land in the scene and the audio mixer, with gaming-stream latency.

- **Pairing.** The first time, a sender asks for a six-digit code: the source's properties show it ("Pairing code:
  123 456. Type it on …"). After that the sender's certificate is pinned and it comes straight in. **Forget paired
  senders** in the properties takes the pins away. Everything is sealed (TLS for control, AES-128-GCM for the media),
  as on every Luch receiver.
- **Several sources are several receivers**: each has its own id, certificate, pins and ports, and its own name.
- **Picture.** H.264 always; HEVC and AV1 offered when this OBS's FFmpeg decodes them (AV1 with dav1d). Decoded by
  FFmpeg, on the GPU through VA-API when there is one ("Decode on the GPU" in the properties), and each picture goes to
  OBS as soon as it is decoded: an unbuffered async source with the sender's timestamps.
- **Sound.** Opus (or raw PCM) through luch-recv's playout: the jitter buffer as short as the network allows, packets
  that never came concealed, copies of earlier packets used. 5 ms at a time into OBS's mixer, on the same clock as
  the picture.
- **Properties.** The name on the network (empty: "OBS: " and the source's name), the codecs offered, the largest
  picture asked for, and what the source shows when nothing is shown (transparent, or the last picture).

Phase 1 is Linux (OBS 30 and later). [TODO.md](TODO.md) has what comes next: Windows and macOS, HDR, several senders
at once, photos, media and presentations.

## How it is made

```
sender ── TLS control, UDP media ──> core/ (Rust staticlib)            src/ (C, the OBS plugin)
                                     luch-recv's network side    ──>   FFmpeg decode ──> obs_source_output_video
                                     (pinned luch-linux commit)  ──>   PCM, 5 ms     ──> obs_source_output_audio
                                     mDNS announcement (mdns-sd) ──>   state         ──> the properties
```

- `core/` is luch-linux's `luch-recv` without GStreamer and D-Bus (`default-features = false`): control, pairing,
  TLS, sealed media, sessions and the sound's playout are the very code the Linux receiver runs, at the commit
  `core/Cargo.toml` pins. What it adds: the picture and sound handed to C callbacks, the code and state for the
  properties, the announcement by a responder of its own (Avahi is not reachable from OBS's Flatpak, nor on Windows
  and macOS). Its C ABI is [`core/include/luch_core.h`](core/include/luch_core.h).
- `src/` is the plugin in C, as OBS plugins are: the source, its properties, and the FFmpeg decoder.
- Only OBS's entry points (`obs_module_*`) are exported; the Rust standard library stays inside the module.

## Installing

Every release (<https://github.com/Luch-stream/luch-obs/releases>) has a Flatpak extension for OBS from Flathub, a
.deb, an .rpm and a tarball for the user's own plugin directory, for x86_64 and aarch64 (the Flatpak x86_64 only:
Flathub has no OBS for aarch64); OBS 30 or newer.
[packaging/INSTALL.md](packaging/INSTALL.md) says how to install each (in English and Russian). The release's module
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

Flatpak: [flatpak/](flatpak/README.md) has the extension's skeleton (`com.obsproject.Studio.Plugin.LuchReceiver`).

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

## License

GPL-3.0-or-later ([LICENSE](LICENSE)).
