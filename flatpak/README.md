# Flatpak extension (skeleton)

`com.obsproject.Studio.Plugin.Luch`: the plugin as an extension of OBS Studio's Flatpak, installed under
`/app/plugins/Luch`, where OBS's Flatpak looks for plugins. Not built in CI yet and not on Flathub.

To build it, the Rust core's crates must be vendored (Flatpak builds offline):

    python3 flatpak-cargo-generator.py ../core/Cargo.lock -o cargo-sources.json   # from flatpak-builder-tools
    flatpak-builder --user --install --force-clean build com.obsproject.Studio.Plugin.Luch.json

Inside OBS's Flatpak the receiver needs only the network, which OBS has (`--share=network`): the announcement is the
plugin's own mDNS responder, not Avahi over D-Bus (which the sandbox does not reach). The FFmpeg it decodes with is
the one OBS's Flatpak ships (`/app/lib`). The SDK branch (`org.kde.Sdk//6.8`) follows OBS's own manifest: check it
against Flathub's `com.obsproject.Studio` before a release.

Before Flathub: `cargo-sources.json` generated and committed, a CI job running `flatpak-builder`, screenshots and
release notes in the metainfo, and the submission (a pull request to flathub/flathub, which the project's owner makes).
