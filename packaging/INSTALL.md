# Luch Receiver for OBS Studio — installing

Needs OBS Studio 30 or newer on Linux (x86_64 or aarch64). After installing, restart OBS and add a source:
**+ → Luch Receiver**. Send to it from any Luch sender (phone, Mac, Windows, Linux, the browser extension): it is
listed as "OBS: <source name>". The first time, the sender asks for a code: it is in the source's properties (and in
OBS's log).

## OBS from Flathub (Flatpak)

    flatpak install --user luch-receiver-VERSION-flatpak-x86_64.flatpak

(x86_64 only: Flathub has no OBS for ARM). It is an extension of `com.obsproject.Studio`; remove it with
`flatpak uninstall --user com.obsproject.Studio.Plugin.LuchReceiver`.

## Ubuntu, Debian, Linux Mint

    sudo apt install ./obs-luch-receiver_VERSION_amd64.deb

## Fedora, openSUSE, ALT Linux

    sudo dnf install ./obs-luch-receiver-VERSION-1.x86_64.rpm        # Fedora
    sudo zypper install ./obs-luch-receiver-VERSION-1.x86_64.rpm     # openSUSE
    sudo apt-get install ./obs-luch-receiver-VERSION-1.x86_64.rpm    # ALT

## Any distribution, without root (Arch, immutable systems, and the rest)

    tar xzf luch-receiver-VERSION-linux-x86_64.tar.gz
    sh luch-receiver-VERSION-linux-x86_64/install.sh

It copies `luch-receiver/` into `~/.config/obs-studio/plugins/` (and into the Flatpak OBS's own plugin directory
when that OBS is installed). `sh install.sh --uninstall` removes it.

---

# Luch Receiver для OBS Studio — установка

Нужен OBS Studio 30 или новее на Linux (x86_64 или aarch64). После установки перезапустите OBS и добавьте источник:
**+ → Luch Receiver**. Отправляйте на него с любого отправителя Луча (телефон, Mac, Windows, Linux, расширение
браузера): он виден как «OBS: <имя источника>». В первый раз отправитель попросит код: он в свойствах источника
(и в журнале OBS).

## OBS из Flathub (Flatpak)

    flatpak install --user luch-receiver-ВЕРСИЯ-flatpak-x86_64.flatpak

(только x86_64: во Flathub нет OBS для ARM). Это расширение `com.obsproject.Studio`; удаление:
`flatpak uninstall --user com.obsproject.Studio.Plugin.LuchReceiver`.

## Ubuntu, Debian, Linux Mint

    sudo apt install ./obs-luch-receiver_ВЕРСИЯ_amd64.deb

## Fedora, openSUSE, ALT Linux

    sudo dnf install ./obs-luch-receiver-ВЕРСИЯ-1.x86_64.rpm        # Fedora
    sudo zypper install ./obs-luch-receiver-ВЕРСИЯ-1.x86_64.rpm     # openSUSE
    sudo apt-get install ./obs-luch-receiver-ВЕРСИЯ-1.x86_64.rpm    # ALT

## Любой дистрибутив, без root (Arch, неизменяемые системы и прочие)

    tar xzf luch-receiver-ВЕРСИЯ-linux-x86_64.tar.gz
    sh luch-receiver-ВЕРСИЯ-linux-x86_64/install.sh

Скрипт копирует `luch-receiver/` в `~/.config/obs-studio/plugins/` (и в каталог плагинов OBS из Flatpak, если он
установлен). `sh install.sh --uninstall` удаляет.
