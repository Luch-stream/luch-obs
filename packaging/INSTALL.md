# Luch Receiver for OBS Studio — installing

Needs OBS Studio 30 or newer on Linux (x86_64 or aarch64). After installing, restart OBS and add a source:
**+ → Luch Receiver**. Send to it from any Luch sender (phone, Mac, Windows, Linux, the browser extension): it is
listed as "OBS: *source name*". The first time, the sender asks for a code: it is in the source's properties (and in
OBS's log).

The commands below name the x86_64 files; on ARM (aarch64) take the files with `aarch64` (`arm64` for the .deb)
in their names. `SHA256SUMS` lists every file's checksum: `sha256sum -c --ignore-missing SHA256SUMS`.

## OBS from Flathub (Flatpak)

    flatpak install --user luch-receiver-VERSION-flatpak-x86_64.flatpak

It needs OBS from Flathub (`flatpak install flathub com.obsproject.Studio`); x86_64 only, as Flathub has no OBS
for ARM. It is an extension of `com.obsproject.Studio`; remove it with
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
браузера): он виден как «OBS: *имя источника*». В первый раз отправитель попросит код: он в свойствах источника
(и в журнале OBS).

В командах ниже названия файлов для x86_64; на ARM (aarch64) берите файлы с `aarch64` в названии (`arm64` у .deb).
Контрольные суммы всех файлов в `SHA256SUMS`: `sha256sum -c --ignore-missing SHA256SUMS`.

## OBS из Flathub (Flatpak)

    flatpak install --user luch-receiver-ВЕРСИЯ-flatpak-x86_64.flatpak

Нужен OBS из Flathub (`flatpak install flathub com.obsproject.Studio`); только x86_64: во Flathub нет OBS для
ARM. Это расширение `com.obsproject.Studio`; удаление:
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

---

# Luch Receiver для OBS Studio — встановлення

Потрібен OBS Studio 30 або новіший на Linux (x86_64 чи aarch64). Після встановлення перезапустіть OBS і додайте
джерело: **+ → Luch Receiver**. Показуйте на нього з будь-якого відправника Luch (телефон, Mac, Windows, Linux,
розширення браузера): у списку він називається «OBS: *назва джерела*». Першого разу відправник попросить код: його видно у
властивостях джерела (і в журналі OBS).

У командах нижче назви файлів для x86_64; на ARM (aarch64) беріть файли з `aarch64` у назві (`arm64` для .deb).
Контрольні суми всіх файлів є в `SHA256SUMS`: `sha256sum -c --ignore-missing SHA256SUMS`.

## OBS із Flathub (Flatpak)

    flatpak install --user luch-receiver-ВЕРСІЯ-flatpak-x86_64.flatpak

Потрібен OBS із Flathub (`flatpak install flathub com.obsproject.Studio`); лише x86_64, бо на Flathub немає OBS для
ARM. Це розширення `com.obsproject.Studio`; вилучити його:
`flatpak uninstall --user com.obsproject.Studio.Plugin.LuchReceiver`.

## Ubuntu, Debian, Linux Mint

    sudo apt install ./obs-luch-receiver_ВЕРСІЯ_amd64.deb

## Fedora, openSUSE, ALT Linux

    sudo dnf install ./obs-luch-receiver-ВЕРСІЯ-1.x86_64.rpm        # Fedora
    sudo zypper install ./obs-luch-receiver-ВЕРСІЯ-1.x86_64.rpm     # openSUSE
    sudo apt-get install ./obs-luch-receiver-ВЕРСІЯ-1.x86_64.rpm    # ALT

## Будь-який дистрибутив, без root (Arch, незмінні системи та інші)

    tar xzf luch-receiver-ВЕРСІЯ-linux-x86_64.tar.gz
    sh luch-receiver-ВЕРСІЯ-linux-x86_64/install.sh

Скрипт копіює `luch-receiver/` в `~/.config/obs-studio/plugins/` (а також у теку плагінів OBS із Flatpak, якщо його
встановлено). `sh install.sh --uninstall` вилучає плагін.
