<p align="center">
  <img src="https://raw.githubusercontent.com/Luch-stream/luch-linux/main/assets/luch.png" width="128" height="128" alt="Luch">
</p>

<h1 align="center">Luch for OBS</h1>

<p align="center">
  <b>Project anything, anywhere.</b><br>
  A Luch receiver inside OBS Studio: any phone or computer mirrors its screen and sound straight into your scene.
</p>

<p align="center">
  <a href="https://github.com/Luch-stream/luch-obs/releases/latest"><img src="https://img.shields.io/github/v/release/Luch-stream/luch-obs?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://github.com/Luch-stream/luch-obs/releases"><img src="https://img.shields.io/github/downloads/Luch-stream/luch-obs/total?style=flat-square&label=downloads" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square" alt="License: GPL-3.0"></a>
  <a href="https://github.com/Luch-stream/luch-obs/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Luch-stream/luch-obs/ci.yml?branch=main&style=flat-square&label=CI" alt="CI"></a>
</p>

<p align="center">
  <a href="https://github.com/Luch-stream/luch-android"><img src="https://img.shields.io/badge/Android-555?style=flat-square&logo=android&logoColor=white" alt="Android"></a>
  <a href="https://github.com/Luch-stream/luch-win"><img src="https://img.shields.io/badge/Windows-555?style=flat-square&logo=data:image/svg%2Bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI2ZmZiIgZD0iTTEgMWgxMC41djEwLjVIMXpNMTIuNSAxSDIzdjEwLjVIMTIuNXpNMSAxMi41aDEwLjVWMjNIMXpNMTIuNSAxMi41SDIzVjIzSDEyLjV6Ii8%2BPC9zdmc%2B&logoColor=white" alt="Windows"></a>
  <a href="https://github.com/Luch-stream/luch-mac"><img src="https://img.shields.io/badge/macOS-555?style=flat-square&logo=apple&logoColor=white" alt="macOS"></a>
  <a href="https://github.com/Luch-stream/luch-linux"><img src="https://img.shields.io/badge/Linux-555?style=flat-square&logo=linux&logoColor=white" alt="Linux"></a>
  <a href="https://github.com/Luch-stream/luch-deck"><img src="https://img.shields.io/badge/Steam%20Deck-555?style=flat-square&logo=steamdeck&logoColor=white" alt="Steam Deck"></a>
  <img src="https://img.shields.io/badge/OBS-FF9F43?style=flat-square&logo=obsstudio&logoColor=white" alt="OBS (this repository)">
  <a href="https://github.com/Luch-stream/luch-linux/tree/main/browser-extension"><img src="https://img.shields.io/badge/Browser%20extension-555?style=flat-square&logo=googlechrome&logoColor=white" alt="Browser extension"></a>
  <a href="https://luch-stream.github.io/"><img src="https://img.shields.io/badge/Docs-555?style=flat-square&logo=readthedocs&logoColor=white" alt="Docs"></a>
</p>

## Download

<p align="center">
  <a href="https://github.com/Luch-stream/luch-obs/releases/latest"><img src="https://img.shields.io/badge/Flatpak-OBS%20from%20Flathub-4A90D9?style=for-the-badge&logo=flatpak&logoColor=white" alt="Flatpak extension"></a>
  <a href="https://github.com/Luch-stream/luch-obs/releases/latest"><img src="https://img.shields.io/badge/.deb-Ubuntu%20%C2%B7%20Debian-E95420?style=for-the-badge&logo=ubuntu&logoColor=white" alt=".deb package"></a>
  <a href="https://github.com/Luch-stream/luch-obs/releases/latest"><img src="https://img.shields.io/badge/.rpm-Fedora%20%C2%B7%20openSUSE%20%C2%B7%20ALT-51A2DA?style=for-the-badge&logo=fedora&logoColor=white" alt=".rpm package"></a>
  <a href="https://github.com/Luch-stream/luch-obs/releases/latest"><img src="https://img.shields.io/badge/tar.gz-any%20Linux-555?style=for-the-badge&logo=linux&logoColor=white" alt="Tarball"></a>
</p>

Linux with OBS Studio 30 or newer. Paste this into a terminal, no root needed. It always takes the latest release (x86_64; on ARM, write `aarch64` in both places):

```sh
u=https://github.com/Luch-stream/luch-obs/releases
v=$(curl -fsSLo /dev/null -w '%{url_effective}' $u/latest) && v=${v##*/v} && cd "$(mktemp -d)" \
  && curl -fsSL $u/download/v$v/luch-receiver-$v-linux-x86_64.tar.gz | tar xz \
  && sh luch-receiver-$v-linux-x86_64/install.sh
```

Restart OBS and add a source: **+ → Luch Receiver**. It shows up on your senders as "OBS: *source name*".
The first time, a sender asks for a code: it is in the source's properties.
Packages, ARM and the Flatpak: [packaging/INSTALL.md](packaging/INSTALL.md).

## What it can do

**🎬 Made for OBS**
- A source like any other: picture in the scene, sound in the audio mixer.
- Several sources are several receivers, each with its own name.
- Pick the name on the network, the codecs, the largest picture, and what shows when nobody is sending: transparent, or the last picture.

**📤 Send from**
- Any Luch sender: an Android phone, a Mac, Windows, Linux, the browser extension. Tried so far with a Mac.

**⚡ Fast**
- Each picture goes to OBS the moment it is decoded. No buffer.
- Decoded on the GPU through VA-API when there is one.
- H.264, HEVC and AV1.
- Decoded in 6-7 ms, about 10 ms end to end by the sender's estimate (a Mac mirroring HEVC at 1662×1080, 57-58 fps).

**🔊 Sound**
- Opus into OBS's mixer, on the same clock as the picture.
- Lost packets hidden, the buffer as short as the network allows.

**🔐 Private**
- A six-digit code the first time. Then the sender is remembered and comes straight in.
- **Forget paired senders** in the properties takes them all away.
- Everything is sealed: TLS for control, AES-128-GCM for picture and sound.

**🔜 Coming**
- Windows and macOS, HDR, several senders at once, photos, media and presentations ([TODO.md](TODO.md)).

## Documentation

- [Installing each package](packaging/INSTALL.md) (English, Russian and Ukrainian)
- [How it works](docs/how-it-works.md): pairing, picture, sound, the Rust core and the C plugin
- [Releases, building and tests](docs/building.md)
- [The Flatpak extension](flatpak/README.md)
- [The Luch docs portal](https://luch-stream.github.io/): installing, using Luch, building on it

## Contributing & thanks

Bugs and ideas: [issues](https://github.com/Luch-stream/luch-obs/issues). Thanks to everyone who helped:

<a href="https://github.com/Luch-stream/luch-obs/graphs/contributors"><img src="https://contrib.rocks/image?repo=Luch-stream/luch-obs" alt="Contributors"></a>

## Community

- Chat: [Discord](https://discord.gg/RSQ4tMJY9W) · [Telegram chat](https://t.me/luch_linux) · news in the [Telegram channel](https://t.me/luch_stream)
- Questions and ideas: [GitHub Discussions](https://github.com/orgs/Luch-stream/discussions)
- Like Luch? [Support it](https://toxblh.com/support/)

## License

GPL-3.0-or-later ([LICENSE](LICENSE)).
