# What comes next

## Phase 1 (this): Linux

- [x] The receiver core: luch-recv's network side as a library (luch-linux `media::Media`, without GStreamer and
      D-Bus), behind a C ABI; the mDNS announcement of its own.
- [x] The source: properties (name, codecs, largest picture, idle picture, the pairing code, paired senders and
      forgetting them), FFmpeg decoding with VA-API, unbuffered async video, Opus into the mixer on the same clock.
- [x] Several sources, several receivers (their own id, pins and ports).
- [x] Tests: the core end to end through its C ABI; the plugin in a headless libobs; luchd's pairing check against
      the core (by hand). CI on Ubuntu 24.04.
- [ ] luchd's pairing check in CI (a job that checks out luch-linux and runs it against `core/examples/serve.rs`).
- [ ] A source renamed keeps the name it is announced under until its settings change (the name is read with them):
      follow the source's `rename` signal when no network name is set.
- [ ] A source removed leaves its receiver's directory (`receivers/<uuid>` in the module's config: id, certificate,
      pins) behind; OBS's undo brings a removed source back with the same uuid, so it is kept for now.
- [x] Flatpak extension (`flatpak/`), its crates in `cargo-sources.json` (an offline cargo build from them checked).
- [x] Tried on a real desktop OBS: OBS 33.0.3 (Flathub Flatpak) on a laptop with ALT Atomic and GNOME, the plugin
      built on Ubuntu 26.04 (FFmpeg 8, the Flatpak's libavcodec.so.62) and put in the user's plugin directory. The Mac
      (Luch.app) found it by mDNS, paired with its code and mirrored HEVC 1662x1080 at 57-58 fps with Opus sound,
      decoded on the GPU (VA-API) in 6-7 ms, about 10 ms end to end by the sender's estimate (2026-12-10).
- [ ] The same with the other senders (Android phone, Windows, luchd, the browser extension).
- [ ] luch-recv's log lines (`eprintln!`) into OBS's log rather than OBS's stderr.
- [x] A release: v0.1.0 (2026-12-10) ships tarballs, .deb and .rpm for x86_64 and aarch64 and the x86_64 Flatpak,
      each installed and run on fresh distributions (and inside OBS's Flatpak) by the release workflow.

## Phase 2: Windows and macOS, HDR, more than one sender

- **Windows and macOS builds.** luch-recv's network side has Linux-only parts to make portable first, in
  luch-linux: `ifname_of` (getifaddrs) and `SO_BINDTODEVICE` in session.rs, the key file's mode in tls.rs, libopus
  opened as `libopus.so.0` (opus.rs). The timestamps: OBS's clock is QueryPerformanceCounter on Windows and
  mach_absolute_time on macOS, not CLOCK_MONOTONIC (core/src/clock.rs). Then CMake per obs-plugintemplate
  (buildspec, the OBS deps for Windows and macOS), FFmpeg from OBS's own deps, D3D11VA and VideoToolbox decoding,
  signed and notarized macOS package, Windows installer; CI on windows-2022 and macos-14.
- **HDR.** 10-bit HEVC and AV1 decoded to P010 (hardware) or I010 and shown in OBS's HDR colour spaces (PQ, HLG):
  the plugin already maps the formats and the transfer (`trc`); to do: say `ten_bit` in the welcome's `hw.video` (luch-recv `Decoder::ten_bit`),
  check against luch-parity's `hdr/` table, and a test with a 10-bit fixture.
- **The hardware decoders in the welcome.** Today only what FFmpeg decodes on the processor is offered and `hw.video`
  is empty (a sender then prefers H.264). Probing VA-API's profiles (vaQueryConfigProfiles) and offering HEVC and AV1
  as hardware would let senders pick them by themselves.
- **Asking in OBS.** An OBS source cannot answer "allow?" today: older senders without encryption and a second
  sender while one shows are refused. A dock (Qt, obs-frontend-api) with Allow/Deny and the code would.
- **Several senders at once into one scene** (a source per sender, made as they come) and sync groups.
- **Parity.** luch-parity drives senders against fake TVs; a receiver side (one scenario set, each receiver checked
  against the same sender driver) would cover this plugin, luch-recv, Mac, Windows and Android receivers alike.

## Phase 3: photos, media, presentations

What a TV receiver also takes (PROTOCOL.md 4d onward): photos (`mode: photos`), cast media (a link or a file the
receiver plays itself, with its controls), PDF and presentations, "now playing" with artwork. In OBS: the picture as
the source's frame, media played by an internal media source (obs-ffmpeg's) whose output this source forwards, and
the now-playing text as a property or a separate text source.

## Needs the project's owner

- ~~The ALS mirror~~: done, [altlinux.space/Luch/luch-obs](https://altlinux.space/Luch/luch-obs) gets every push and release.
- A listing on the OBS forums (Resources → Plugins), and Flathub (`com.obsproject.Studio.Plugin.LuchReceiver`): submissions
  in the owner's name.
