#!/bin/sh
# In a fresh container of a distribution: OBS from its own repositories, then one of the release's packages
# installed as a person would, then the smoke test finds the module where OBS looks for it, loads it in OBS's
# libobs, pairs a sender and mirrors into it (picture and sound).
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
	bin=- data=-
	;;
rpm)
	case "$ID" in
	fedora) dnf install -y -q "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
	altlinux) apt-get install -y -qq "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
	esac
	bin=- data=-
	;;
esac

Xvfb :99 -screen 0 1280x720x24 >/dev/null 2>&1 &
export DISPLAY=:99
sleep 2
timeout 120 "$dist/luch-receiver-smoke" --search "$bin" "$data" "$dist/sender" "$dist/testsrc-320x240.h264"
