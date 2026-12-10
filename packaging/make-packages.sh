#!/bin/sh
# The release's packages from a built module: a tarball for the user's plugin directory (with install.sh), a .deb
# and an .rpm for the system's.
#
#   packaging/make-packages.sh MODULE.so VERSION ARCH OUT_DIR      (ARCH: x86_64 or aarch64)
#
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu
so=$1 version=$2 arch=$3 out=$4
src=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Tarball: luch-receiver/ as OBS wants it in ~/.config/obs-studio/plugins, install.sh and the instructions next to it.
name=luch-receiver-$version-linux-$arch
mkdir -p "$work/$name/luch-receiver/bin/64bit" "$work/$name/luch-receiver/data"
install -m755 "$so" "$work/$name/luch-receiver/bin/64bit/luch-receiver.so"
cp -R "$src/data/." "$work/$name/luch-receiver/data/"
install -m755 "$src/packaging/install.sh" "$work/$name/install.sh"
cp "$src/packaging/INSTALL.md" "$src/LICENSE" "$work/$name/"
tar -C "$work" -czf "$out/$name.tar.gz" "$name"

# .deb: Debian and Ubuntu keep OBS's modules in /usr/lib/<multiarch>/obs-plugins.
case $arch in
x86_64) deb_arch=amd64 multiarch=x86_64-linux-gnu ;;
aarch64) deb_arch=arm64 multiarch=aarch64-linux-gnu ;;
*) echo "unknown arch $arch" >&2; exit 1 ;;
esac
d=$work/deb
mkdir -p "$d/DEBIAN" "$d/usr/lib/$multiarch/obs-plugins" "$d/usr/share/obs/obs-plugins/luch-receiver" \
	"$d/usr/share/doc/obs-luch-receiver"
install -m644 "$so" "$d/usr/lib/$multiarch/obs-plugins/luch-receiver.so"
cp -R "$src/data/." "$d/usr/share/obs/obs-plugins/luch-receiver/"
cp "$src/LICENSE" "$d/usr/share/doc/obs-luch-receiver/copyright"
cat >"$d/DEBIAN/control" <<CONTROL
Package: obs-luch-receiver
Version: $version
Architecture: $deb_arch
Maintainer: Luch <https://github.com/Luch-stream/luch-obs>
Depends: obs-studio (>= 30), libva2, libva-drm2, libc6 (>= 2.39)
Section: video
Priority: optional
Homepage: https://github.com/Luch-stream/luch-obs
Description: Luch Receiver for OBS Studio
 An OBS source that is a Luch receiver: phones, Macs, Windows and Linux computers
 running Luch find it on the network and mirror their screen and sound into it.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$d" "$out/obs-luch-receiver_${version}_$deb_arch.deb" >/dev/null

# .rpm: Fedora, openSUSE and ALT keep them in /usr/lib64/obs-plugins. The module links to libobs.so.0, the name
# every OBS has (Ubuntu 24.04's OBS 30 is only that; the others install it next to libobs.so.30), but no package
# says it provides it: the requirement is OBS itself instead.
r=$work/rpm
mkdir -p "$r/SOURCES" "$r/SPECS"
cp "$so" "$r/SOURCES/luch-receiver.so"
cp -R "$src/data" "$r/SOURCES/data"
cp "$src/LICENSE" "$r/SOURCES/LICENSE"
cat >"$r/SPECS/obs-luch-receiver.spec" <<SPEC
Name: obs-luch-receiver
Version: $version
Release: 1
Summary: Luch Receiver for OBS Studio
License: GPL-3.0-or-later
URL: https://github.com/Luch-stream/luch-obs
Requires: obs-studio >= 30
%global debug_package %{nil}
%global __strip /bin/true
%global __requires_exclude ^libobs\\.so
%description
An OBS source that is a Luch receiver: phones, Macs, Windows and Linux computers
running Luch find it on the network and mirror their screen and sound into it.
%install
install -Dm755 %{_sourcedir}/luch-receiver.so %{buildroot}/usr/lib64/obs-plugins/luch-receiver.so
mkdir -p %{buildroot}/usr/share/obs/obs-plugins/luch-receiver
cp -R %{_sourcedir}/data/. %{buildroot}/usr/share/obs/obs-plugins/luch-receiver/
install -Dm644 %{_sourcedir}/LICENSE %{buildroot}/usr/share/licenses/obs-luch-receiver/LICENSE
%files
/usr/lib64/obs-plugins/luch-receiver.so
/usr/share/obs/obs-plugins/luch-receiver
/usr/share/licenses/obs-luch-receiver/LICENSE
SPEC
rpmbuild --quiet -bb --define "_topdir $r" --target "$arch" "$r/SPECS/obs-luch-receiver.spec"
cp "$r"/RPMS/*/obs-luch-receiver-*.rpm "$out/"
ls -l "$out"
