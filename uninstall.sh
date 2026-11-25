#!/usr/bin/env bash
# Remove NIRUSID: the program, its desktop entry and icon, and give SID
# files back to the player that opened them before NIRUSID was installed.
#
#   ./uninstall.sh           keep settings, playlists, favourites and history
#   ./uninstall.sh --purge   also remove ~/.config/nirusid, the playlists and
#                            the index cache
# Your music is never touched.
set -euo pipefail
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"
STATE="$DATA/nirusid"
MIME_RECORD="$STATE/mime-default-before"
APPS="$DATA/applications"

# Put the previous default back, but only where NIRUSID still is the
# default: a player chosen since then is left alone.
if [[ -f $MIME_RECORD ]]; then
  while IFS='=' read -r type before; do
    [[ -n $type ]] || continue
    now="$(command -v xdg-mime >/dev/null 2>&1 && xdg-mime query default "$type" 2>/dev/null || true)"
    [[ $now == nirusid.desktop ]] || continue
    if [[ -n $before && $before != none && $before != nirusid.desktop ]]; then
      xdg-mime default "$before" "$type" 2>/dev/null || true
      printf "%s opens with %s again\n" "$type" "$before"
    else
      # There was no default: take NIRUSID out of mimeapps.list.
      list="$CONFIG/mimeapps.list"
      if [[ -f $list ]]; then
        sed -i -e "\\|^$type=nirusid\\.desktop;\\{0,1\\}\$|d" \
          -e "s|^\\($type=\\)nirusid\\.desktop;|\\1|" \
          -e "s|^\\($type=.*\\);nirusid\\.desktop|\\1|" "$list"
      fi
      printf "%s has no default player again\n" "$type"
    fi
  done < "$MIME_RECORD"
  rm -f "$MIME_RECORD"
fi

rm -f "$HOME/.local/bin/nirusid" "$APPS/nirusid.desktop" "$DATA/icons/hicolor/scalable/apps/nirusid.svg"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" >/dev/null 2>&1 || true

if [[ ${1:-} == --purge ]]; then
  rm -rf "$CONFIG/nirusid" "$STATE" "$CACHE/nirusid"
  printf "Removed NIRUSID, its settings, playlists, favourites, history and index cache.\n"
else
  printf "Removed NIRUSID. Settings, playlists, favourites and history were kept (--purge removes them).\n"
fi
printf "Your music was not touched.\n"
