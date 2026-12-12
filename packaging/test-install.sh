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
# A step that takes too long fails with its name, instead of the job sitting there until CI kills it: ALT's main
# mirror served ~25 KB/s for hours on 2026-12-11, and v0.1.1's ALT jobs failed on it (as luch-linux's install test).
fail() { printf '::error::%s\n' "$*" >&2; exit 1; }
limit() { # seconds what command...: runs it with no input (a question gets no answer instead of waiting)
	l_s=$1 l_what=$2
	shift 2
	timeout "$l_s" "$@" </dev/null && return 0
	l_code=$?
	[ "$l_code" = 124 ] && fail "$l_what took over $l_s s (a slow mirror?)"
	fail "$l_what failed ($l_code)"
}
# ALT: the image's mirror (ftp.altlinux.org), else the next of the mirrors its sources.list.d lists, whichever
# answers apt-get update in time; that mirror then serves every package.
alt_mirror() {
	for m in http://ftp.altlinux.org/pub/distributions/ALTLinux http://mirror.yandex.ru/altlinux \
		http://distrib-coffee.ipsl.jussieu.fr/pub/linux/altlinux http://mirror.cs.msu.ru/alt; do
		sed -i -E "s|^(rpm \[alt\]) [^ ]+ |\1 $m |" /etc/apt/sources.list.d/alt.list
		t0=$(date +%s)
		if timeout 180 apt-get update -qq </dev/null; then
			echo "ALT mirror: $m ($(($(date +%s) - t0)) s)"
			return 0
		fi
		echo "::warning::ALT mirror $m: apt-get update failed or took over 180 s, trying the next"
	done
	fail "no ALT Sisyphus mirror answered apt-get update within 180 s"
}
case "$ID" in
ubuntu | debian)
	export DEBIAN_FRONTEND=noninteractive
	limit 300 "apt-get update" apt-get update -qq -o Acquire::Retries=3
	limit 600 "OBS and Xvfb" apt-get install -y -qq -o Acquire::Retries=3 --no-install-recommends \
		obs-studio xvfb libgl1-mesa-dri libegl1 ca-certificates >/dev/null
	;;
fedora)
	limit 600 "OBS and Xvfb" dnf install -y -q obs-studio xorg-x11-server-Xvfb mesa-dri-drivers mesa-libEGL >/dev/null
	;;
arch)
	limit 600 "OBS and Xvfb" pacman -Syu --noconfirm --needed obs-studio xorg-server-xvfb mesa >/dev/null
	;;
altlinux)
	alt_mirror
	limit 600 "OBS and Xvfb" apt-get install -y -qq obs-studio xorg-xvfb mesa-dri-drivers libEGL >/dev/null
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
	limit 300 "the .deb" apt-get install -y -qq "$dist"/obs-luch-receiver_*_amd64.deb >/dev/null
	so=$(dpkg -L obs-luch-receiver | grep '/luch-receiver\.so$')
	;;
rpm)
	case "$ID" in
	fedora) limit 300 "the .rpm" dnf install -y -q "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
	altlinux) limit 300 "the .rpm" apt-get install -y -qq "$dist"/obs-luch-receiver-*.x86_64.rpm >/dev/null ;;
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
