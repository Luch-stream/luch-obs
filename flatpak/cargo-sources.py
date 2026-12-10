#!/usr/bin/env python3
"""cargo-sources.json for flatpak-builder: the core's crates (core/Cargo.lock) as sources, so it builds offline.

    cargo vendor --manifest-path core/Cargo.toml --locked VENDOR_DIR >/dev/null
    python3 flatpak/cargo-sources.py core/Cargo.lock VENDOR_DIR > flatpak/cargo-sources.json

crates.io crates are fetched as their .crate archives (the lock file's sha256). luch-linux's crates come from a git
checkout at the locked commit; their Cargo.toml is the one `cargo vendor` wrote, with the workspace's inherited keys
filled in (a member of a workspace does not build alone otherwise). Everything goes to cargo/vendor, and
cargo/config.toml points crates.io and the git source there (the manifest's CARGO_HOME is that cargo/ directory).

SPDX-License-Identifier: GPL-3.0-or-later
"""
import json
import os
import sys
import tomllib
from urllib.parse import urlparse, parse_qs

VENDOR = "cargo/vendor"


def checksum_file(dest, package):
    return {
        "type": "inline",
        "contents": json.dumps({"package": package, "files": {}}),
        "dest": dest,
        "dest-filename": ".cargo-checksum.json",
    }


def main(lock_path, vendor_dir):
    with open(lock_path, "rb") as f:
        lock = tomllib.load(f)
    sources = []
    git_repos = {}  # (url, commit) -> checkout dir
    replaced = {}  # cargo source id -> (url, rev)
    for p in lock["package"]:
        src = p.get("source")
        if not src:
            continue  # the core itself
        name, version = p["name"], p["version"]
        if src == "registry+https://github.com/rust-lang/crates.io-index":
            dest = f"{VENDOR}/{name}-{version}"
            sources.append({
                "type": "archive",
                "archive-type": "tar-gzip",
                "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
                "sha256": p["checksum"],
                "dest": dest,
            })
            sources.append(checksum_file(dest, p["checksum"]))
        elif src.startswith("git+"):
            u = urlparse(src[4:])
            commit = u.fragment
            url = f"{u.scheme}://{u.netloc}{u.path}"
            rev = parse_qs(u.query).get("rev", [commit])[0]
            replaced[src.split("#")[0]] = (url, rev)
            key = (url, commit)
            if key not in git_repos:
                checkout = f"flatpak-cargo/git/{os.path.basename(u.path)}-{commit[:8]}"
                git_repos[key] = checkout
                sources.append({"type": "git", "url": url, "commit": commit, "dest": checkout})
            checkout = git_repos[key]
            dest = f"{VENDOR}/{name}-{version}"
            with open(os.path.join(vendor_dir, name, "Cargo.toml")) as f:
                manifest = f.read()
            sources.append({
                "type": "shell",
                "commands": [f"mkdir -p {dest}", f"cp -r --reflink=auto {checkout}/{name}/. {dest}/"],
            })
            sources.append({"type": "inline", "contents": manifest, "dest": dest, "dest-filename": "Cargo.toml"})
            sources.append(checksum_file(dest, None))
        else:
            sys.exit(f"{name} {version}: source {src} is not handled")
    config = [
        "[source.vendored-sources]",
        f'directory = "{VENDOR}"',
        "",
        "[source.crates-io]",
        'replace-with = "vendored-sources"',
    ]
    for sid, (url, rev) in sorted(replaced.items()):
        config += ["", f'[source."{sid}"]', f'git = "{url}"', f'rev = "{rev}"', 'replace-with = "vendored-sources"']
    sources.append({
        "type": "inline",
        "contents": "\n".join(config) + "\n",
        "dest": "cargo",
        "dest-filename": "config.toml",
    })
    json.dump(sources, sys.stdout, indent=4)
    sys.stdout.write("\n")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
