# Luch for OBS Studio: how it works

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

Phase 1 is Linux (OBS 30 and later). [TODO.md](../TODO.md) has what comes next: Windows and macOS, HDR, several senders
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
  and macOS). It listens on IPv4 and IPv6 at the same ports and announces only the addresses of this computer's
  LAN interfaces (never Docker's `docker0`, `br-…` and `veth…`, a VM's bridge or a VPN's tunnel, unless that is the
  only network; PROTOCOL.md 2), or of the one chosen under "Announce on" in the properties, and follows them as
  networks come and go. Its C ABI is [`core/include/luch_core.h`](../core/include/luch_core.h).
- `src/` is the plugin in C, as OBS plugins are: the source, its properties, and the FFmpeg decoder.
- Only OBS's entry points (`obs_module_*`) are exported; the Rust standard library stays inside the module.
