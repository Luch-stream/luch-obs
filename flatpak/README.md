# Flatpak extension

`com.obsproject.Studio.Plugin.LuchReceiver`: the plugin as an extension of OBS Studio's Flatpak, installed under
`/app/plugins/LuchReceiver`, where OBS's Flatpak looks for plugins. Each release ships it as a bundle,
`luch-receiver-VERSION-flatpak-x86_64.flatpak` (x86_64 only: Flathub has no OBS for aarch64). The release workflow
(`.github/workflows/release.yml`, job `flatpak`) builds it with `flatpak-builder`, installs it next to OBS from Flathub
and runs the smoke test inside OBS's sandbox; run by hand (workflow_dispatch) it builds and checks without publishing.
It is not on Flathub yet.

Flatpak builds offline: the Rust core's crates are sources of their own, in `cargo-sources.json` (committed). After
a change of `core/Cargo.lock` it is made again with

    cargo vendor --manifest-path core/Cargo.toml --locked /tmp/luch-vendor >/dev/null
    python3 flatpak/cargo-sources.py core/Cargo.lock /tmp/luch-vendor > flatpak/cargo-sources.json

(crates.io crates as their `.crate` archives; luch-linux's from a git checkout at the locked commit, with the
Cargo.toml `cargo vendor` wrote, the workspace's inherited keys filled in). Then

    flatpak-builder --user --install --force-clean build flatpak/com.obsproject.Studio.Plugin.LuchReceiver.json

Inside OBS's Flatpak the receiver needs only the network, which OBS has (`--share=network`): the announcement is the
plugin's own mDNS responder, not Avahi over D-Bus (which the sandbox does not reach). The FFmpeg it decodes with is
the one OBS's Flatpak ships (`/app/lib`). The SDK (`org.freedesktop.Sdk//26.08`) is the runtime OBS 33's Flatpak
runs on (`flatpak info com.obsproject.Studio`): check it again before a release.

Before Flathub: screenshots and release notes in the metainfo, and the submission (a pull request to
flathub/flathub, which the project's owner makes).
