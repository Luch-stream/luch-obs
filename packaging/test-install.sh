#!/bin/sh
# In a fresh container of a distribution: OBS from its own repositories, then one of the release's packages
# installed as a person would, then the smoke test finds the module where OBS looks for it, loads it in OBS's
# libobs, pairs a sender and mirrors into it (picture and sound). OBS itself is started first: its log must say it
# loaded the plugin from where the package put it.
#
#   sh packaging/test-install.sh tarball|deb|rpm DIST_DIR      (DIST_DIR: the packages, luch-receiver-smoke,
#                                                               sender and the test picture)
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu
kind=$1 dist=$(cd "$2" && pwd)
. /etc/os-release
echo "== $PRETTY_NAME: $kind"
case "$ID" in
ubuntu | debian)
	export DEBIAN_FRONTEND=noninteractive
	apt-get update -qq
	apt-get install -y -qq --no-install-recommends obs-studio xvfb libgl1-mesa-dri libegl1 ca-certificates >/dev/null
	;;
fedora)
	dnf install -y -q obs-studio xorg-x11-server-Xvfb mesa-dri-drivers mesa-libEGL >/dev/null
	;;
arch)
	pacman -Syu --noconfirm --needed obs-studio xorg-server-xvfb mesa >/dev/null
	;;
altlinux)
	apt-get update -qq
	apt-get install -y -qq obs-studio xorg-xvfb mesa-dri-drivers libEGL >/dev/null
	;;
*) echo "unknown distribution $ID" >&2; exit 1 ;;
esac
echo "OBS: $(obs --version 2>/dev/null || echo '?')"

case $kind in
tarball)
	tmp=$(mktemp -d)
	tar -C "$tmp" -xzf "$dist"/luch-receiver-*-linux-x86_64.tar.gz
	sh "$tmp"/luch-receiver-*/install.sh
	bin="$HOME/.config/obs-studio/plugins/%module%/bin/64bit"
	data="$HOME/.config/obs-studio/plugins/%module%/data"
	;;
deb)
	apt-get install -y -qq "$dist"/obs-luch-receiver_*_amd64.deb >/dev/null
	so=$(dpkg -L obs-luch-receiver | grep '/luch-receiver\.so$')
	;;
rpm)
	case "$ID" in
	fedora) dnf install -y -q "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
	altlinux) apt-get install -y -qq "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
	esac
	so=$(rpm -ql obs-luch-receiver | grep '/luch-receiver\.so$')
	;;
esac
if [ -n "${so:-}" ]; then
	echo "the package put the module at $so"
	bin=$(dirname "$so") data=/usr/share/obs/obs-plugins/%module%
fi

Xvfb :99 -screen 0 1280x720x24 >/dev/null 2>&1 &
export DISPLAY=:99 QT_QPA_PLATFORM=xcb
sleep 2

# OBS itself, as a person starts it: its own log says whether it found and loaded the plugin.
logs="$HOME/.config/obs-studio/logs"
# Bounded: a dialog, or an OBS that does not quit on SIGTERM, must not hold the test (on Fedora it hung for hours).
# Plain kill and the shell's own wait only: minimal images have no pkill.
obs --disable-shutdown-check >/tmp/obs.out 2>&1 &
obs=$!
for _ in $(seq 1 60); do
	grep -qs "\[luch-obs\] loaded" "$logs"/* && break
	sleep 1
done
kill -TERM $obs 2>/dev/null || true
for _ in $(seq 1 10); do
	[ -d /proc/$obs ] && ! grep -qs '^State:.*Z' /proc/$obs/status || break
	sleep 1
done
kill -KILL $obs 2>/dev/null || true
wait $obs 2>/dev/null || true
echo "OBS stopped"
if ! grep -hs "luch" "$logs"/*; then
	echo "OBS did not load the plugin; its output and log:" >&2
	tail -30 /tmp/obs.out >&2
	cat "$logs"/* 2>/dev/null | grep -iE "plugin|module|error" | tail -30 >&2
	exit 1
fi
grep -qs "\[luch-obs\] loaded" "$logs"/* || { echo "OBS did not load the plugin" >&2; exit 1; }

# Then a sender pairs with it and mirrors into it, in OBS's libobs.
timeout -k 10 120 "$dist/luch-receiver-smoke" --search "$bin" "$data" "$dist/sender" "$dist/testsrc-320x240.h264"
