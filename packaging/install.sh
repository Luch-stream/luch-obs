#!/bin/sh
# Installs Luch Receiver for the current user, where OBS Studio looks for plugins of its own user:
#   ~/.config/obs-studio/plugins/luch-receiver/            (OBS from the distribution or from obsproject.com)
#   ~/.var/app/com.obsproject.Studio/config/obs-studio/... (OBS from Flathub, when it is installed)
# Run it from the unpacked archive: sh install.sh   (sh install.sh --uninstall removes it again)
#
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu
here=$(cd "$(dirname "$0")" && pwd)
config=${XDG_CONFIG_HOME:-$HOME/.config}
targets="$config/obs-studio/plugins"
if [ -d "$HOME/.var/app/com.obsproject.Studio" ]; then
	targets="$targets $HOME/.var/app/com.obsproject.Studio/config/obs-studio/plugins"
fi
for t in $targets; do
	if [ "${1:-}" = "--uninstall" ]; then
		rm -rf "$t/luch-receiver" && echo "removed $t/luch-receiver"
		continue
	fi
	mkdir -p "$t"
	rm -rf "$t/luch-receiver.new"
	cp -R "$here/luch-receiver" "$t/luch-receiver.new"
	rm -rf "$t/luch-receiver"
	mv "$t/luch-receiver.new" "$t/luch-receiver"
	echo "installed into $t/luch-receiver"
done
[ "${1:-}" = "--uninstall" ] || echo "Restart OBS Studio, then add a source: + → Luch Receiver."
