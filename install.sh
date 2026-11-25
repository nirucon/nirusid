#!/usr/bin/env bash
# NIRUSID installer: builds this source tree with cargo and installs the
# program for the current user in ~/.local. NIRUSID links the system's
# libsidplayfp, so it is built on each computer instead of downloaded.
#
#   ./install.sh               install missing build packages (asks first),
#                              build, install, make NIRUSID the SID player
#   ./install.sh --yes         install missing packages without asking
#   ./install.sh --no-deps     never install system packages
#   ./install.sh --no-default  leave the default player for .sid files alone
#
# Build packages per distribution (installed with sudo when missing):
#   Debian/Ubuntu: libsidplayfp-dev pkg-config g++ cargo
#   Arch:          libsidplayfp pkgconf gcc rust
#   Void:          libsidplayfp-devel pkg-config gcc cargo
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"
BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor/scalable/apps"
STATE="$DATA/nirusid"
MIME_RECORD="$STATE/mime-default-before"
MIME_TYPES="audio/prs.sid audio/x-sid"
B=$'\033[1m'; G=$'\033[32m'; Y=$'\033[33m'; R=$'\033[31m'; N=$'\033[0m'

ASSUME_YES=0
DEPS=1
DEFAULT=1
[[ ${NIRUSID_ASSUME_YES:-${NIRUX_ASSUME_YES:-0}} == 1 ]] && ASSUME_YES=1
[[ ${NIRUSID_NO_DEFAULT:-0} == 1 ]] && DEFAULT=0
for arg in "$@"; do
  case "$arg" in
    -y|--yes) ASSUME_YES=1 ;;
    --no-deps) DEPS=0 ;;
    --no-default) DEFAULT=0 ;;
    -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) printf "%sERROR%s unknown option: %s (try --help)\n" "$R" "$N" "$arg"; exit 2 ;;
  esac
done
[[ $(id -u) != 0 ]] || { echo "Run ./install.sh as your own user, not root." >&2; exit 1; }

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
printf "%sNIRUSID %s%s: SID music player, built from source\n\n" "$B" "$VERSION" "$N"

# A rustup toolchain in ~/.cargo/bin counts too.
[[ -x "$HOME/.cargo/bin/cargo" ]] && export PATH="$PATH:$HOME/.cargo/bin"

# Read only what is needed: sourcing os-release would overwrite VERSION.
OS_ID=unknown; OS_LIKE=""
if [[ -r /etc/os-release ]]; then
  OS_ID="$(sed -n 's/^ID=//p' /etc/os-release | tr -d '"')"
  OS_LIKE=" $(sed -n 's/^ID_LIKE=//p' /etc/os-release | tr -d '"') "
fi
if [[ "$OS_ID" =~ ^(arch|omarchy|cachyos|endeavouros|manjaro)$ ]] || [[ "$OS_LIKE" == *" arch "* ]]; then PM=pacman
elif [[ "$OS_ID" =~ ^(void|voidlinux)$ ]]; then PM=xbps
elif [[ "$OS_ID" =~ ^(debian|ubuntu|linuxmint|pop)$ ]] || [[ "$OS_LIKE" == *" debian "* ]] || [[ "$OS_LIKE" == *" ubuntu "* ]]; then PM=apt
else PM=unknown
fi
if [[ $PM == unknown ]]; then
  if command -v xbps-install >/dev/null 2>&1; then PM=xbps
  elif command -v pacman >/dev/null 2>&1; then PM=pacman
  elif command -v apt-get >/dev/null 2>&1; then PM=apt
  fi
fi

pkg() { # NAME -> the package for this package manager
  case "$PM:$1" in
    apt:sid) echo libsidplayfp-dev ;; pacman:sid) echo libsidplayfp ;; xbps:sid) echo libsidplayfp-devel ;;
    apt:pkgconfig) echo pkg-config ;; pacman:pkgconfig) echo pkgconf ;; xbps:pkgconfig) echo pkg-config ;;
    apt:cxx) echo g++ ;; pacman:cxx|xbps:cxx) echo gcc ;;
    apt:cargo|xbps:cargo) echo cargo ;; pacman:cargo) echo rust ;;
  esac
}

missing=()
command -v cargo >/dev/null 2>&1 || missing+=(cargo)
command -v c++ >/dev/null 2>&1 || command -v g++ >/dev/null 2>&1 || missing+=(cxx)
command -v pkg-config >/dev/null 2>&1 || command -v pkgconf >/dev/null 2>&1 || missing+=(pkgconfig)
if ! { command -v pkg-config >/dev/null 2>&1 && pkg-config --exists 'libsidplayfp >= 2.6'; }; then
  missing+=(sid)
fi

if [[ ${#missing[@]} -gt 0 ]]; then
  packages=()
  for m in "${missing[@]}"; do p="$(pkg "$m")"; [[ -n $p ]] && packages+=("$p"); done
  printf "DEPENDENCIES (to build)\n"
  for m in "${missing[@]}"; do printf "  %s•%s %s\n" "$Y" "$N" "$(pkg "$m")"; done
  if [[ $DEPS == 0 || $PM == unknown || ${#packages[@]} -eq 0 ]]; then
    printf "\n%sMissing:%s %s\nInstall them with your package manager, then run ./install.sh again.\n" "$R" "$N" "${missing[*]}"
    printf "Debian/Ubuntu: libsidplayfp-dev pkg-config g++ cargo   Arch: libsidplayfp pkgconf gcc rust   Void: libsidplayfp-devel pkg-config gcc cargo\n"
    exit 1
  fi
  if [[ $ASSUME_YES == 0 ]]; then
    if [[ ! -t 0 ]]; then
      printf "%sPackages are missing and there is no terminal to ask for permission.%s\nRun in a terminal, or with --yes.\n" "$R" "$N"
      exit 1
    fi
    printf "\nInstall them with sudo? [Y/n] "
    read -r ans
    [[ ${ans:-Y} =~ ^[Yy]$ ]] || { printf "Installation cancelled.\n"; exit 1; }
  fi
  case $PM in
    pacman) sudo pacman -S --needed --noconfirm "${packages[@]}" ;;
    xbps) sudo xbps-install -Sy "${packages[@]}" ;;
    apt) sudo apt-get update; sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y "${packages[@]}" ;;
  esac
  hash -r
  pkg-config --exists 'libsidplayfp >= 2.6' || { printf "%sERROR%s libsidplayfp 2.6 or newer was not found after installing.\n" "$R" "$N"; exit 1; }
fi
printf "libsidplayfp %s found\n" "$(pkg-config --modversion libsidplayfp)"

# Rust 1.85 or newer (Debian 13 ships 1.85).
rust_ver="$( (rustc --version 2>/dev/null || true) | awk '{print $2}')"
if [[ -z $rust_ver ]] || [[ "$(printf '%s\n%s\n' 1.85.0 "$rust_ver" | sort -V | head -1)" != 1.85.0 ]]; then
  printf "%sERROR%s Rust 1.85 or newer is needed (found %s). Update it (rustup update) or the distribution's cargo.\n" "$R" "$N" "${rust_ver:-none}"
  exit 1
fi

printf "Building NIRUSID %s with Rust %s…\n" "$VERSION" "$rust_ver"
cargo build --release --locked
BINARY="${CARGO_TARGET_DIR:-$ROOT/target}/release/nirusid"
"$BINARY" --version | grep -qx "NIRUSID $VERSION" || { printf "%sERROR%s the built program does not run.\n" "$R" "$N"; exit 1; }

mkdir -p "$BIN" "$APPS" "$ICONS" "$STATE"
# An atomic rename: a running NIRUSID keeps its old file.
install -m 0755 "$BINARY" "$BIN/.nirusid.new.$$"
mv -f "$BIN/.nirusid.new.$$" "$BIN/nirusid"
install -m 0644 assets/nirusid.svg "$ICONS/nirusid.svg"
sed "s|^Exec=nirusid |Exec=$BIN/nirusid |" assets/nirusid.desktop > "$APPS/nirusid.desktop"
chmod 0644 "$APPS/nirusid.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$DATA/icons/hicolor" >/dev/null 2>&1 || true
printf "%s✓%s Installed %s\n" "$G" "$N" "$BIN/nirusid"
printf "%s✓%s Desktop entry %s\n" "$G" "$N" "$APPS/nirusid.desktop"

# NIRUSID opens .sid files: made the default once, recording what opened
# them before (uninstall.sh puts that back). A player chosen later is kept.
if [[ $DEFAULT == 1 ]] && command -v xdg-mime >/dev/null 2>&1; then
  if [[ -f $MIME_RECORD ]]; then
    printf "%s✓%s Default for SID files was set before; your current choice is kept\n" "$G" "$N"
  else
    before=""
    for t in $MIME_TYPES; do
      now="$(xdg-mime query default "$t" 2>/dev/null || true)"
      # Without an explicit default xdg-mime names the first program that
      # declares the type, which is NIRUSID itself once it is installed.
      [[ $now == nirusid.desktop ]] && now=""
      before+="$t=${now:-none}"$'\n'
      xdg-mime default nirusid.desktop "$t" 2>/dev/null || true
    done
    printf '%s' "$before" > "$MIME_RECORD"
    printf "%s✓%s NIRUSID now opens SID files (before: %s)\n" "$G" "$N" "$(tr '\n' ' ' < "$MIME_RECORD")"
  fi
fi

# Sound goes through pw-cat, pacat or aplay.
if ! command -v pw-cat >/dev/null 2>&1 && ! command -v pacat >/dev/null 2>&1 && ! command -v aplay >/dev/null 2>&1; then
  printf "%sNote:%s no pw-cat, pacat or aplay found; install PipeWire, pulseaudio-utils or alsa-utils for sound.\n" "$Y" "$N"
fi
command -v flac >/dev/null 2>&1 || command -v ffmpeg >/dev/null 2>&1 || \
  printf "Optional: install flac (or ffmpeg) to export FLAC as well as WAV.\n"
printf "\nRun: nirusid   (library: ~/Music/SID, change it with F2)\n"
