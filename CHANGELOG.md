# Changelog

# NIRUSID 0.3.0 (2026-12-12)

Nirufont via NIRUKIT 0.11.0; old fonts remain the fallback. The text is
drawn in Nirufont Mono (NIRUKIT's font pattern: Nirufont Mono,
JetBrainsMono Nerd Font, JetBrains Mono, DejaVu Sans Mono) when Nirufont
is installed; without it the app looks as before. A `font_path` the user
set still wins.

# NIRUSID 0.2.0

The suite's key standard and look from NIRUKIT 0.6.0 (`nirukit::keys`,
`nirukit::look`); needs NIRUKIT 0.6.0.

- `?` and `F1` open the suite's help overlay with every key, drawn from the
  same key table the keys are read from (so the help cannot drift from the
  keys). It scrolls when the window is short; `Esc`, `?`, `F1`, `q` or a
  click outside closes it. In the search and in a name prompt `?` types and
  `F1` shows the keys. The mouse line of the old help is in the README.
- `Ctrl+W` quits, like `q` and `Ctrl+Q`; `Ctrl+Q` and `Ctrl+W` now also quit
  from the search, settings and a name prompt.
- All earlier keys keep working, `q` included, with the same modifiers as
  before (as hidden entries of the key table): Alt with a key acts as the
  key, Shift with Space plays or pauses, Ctrl+Shift+S, Ctrl+Shift+F and
  Ctrl+Shift+Q work like Ctrl+S, Ctrl+F and Ctrl+Q, Ctrl or Alt with Left
  or Right seeks, Ctrl with Up or Down moves in the playlist, and Enter,
  Backspace, Delete, Esc, F1 to F5 and the page keys act with any of Ctrl,
  Alt and Shift.
- HiDPI: the frame, the panels, text and the pixel font follow the suite's
  scale (`NIRU_UI_SCALE`, `ui_scale` in `~/.config/niruwm/appearance.toml`,
  else `Xft.dpi`); at scale 1 nothing changes.
- Errors read "Could not save the playlist: REASON", "Could not export the
  tune: REASON", "Could not play FILE: REASON".

# NIRUSID 0.1.2

- The window toolkit comes from NIRUKIT 0.2.0, the crate shared by the
  NIRUX GUI apps, instead of an old copy of its own. The window looks the
  same (checked with golden images of every view in three themes).
- Drawn tile by tile into shared memory instead of a framebuffer of the
  whole window: 5 MB less memory, same CPU while music plays.
- Picks up the kit's newer text code (memory-mapped font, cached
  `fc-match`), the keyboard layout reload and the window-close handling.

# NIRUSID 0.1.1

- The installer sets NIRUSID as the explicit default for SID files and no
  longer records NIRUSID itself as the player that opened them before.

# NIRUSID 0.1.0

The first release: a SID music player for NIRUX, as an extra.

- libsidplayfp with reSIDfp through a small C++ shim, for libsidplayfp 2.6
  to 3.x (both play interfaces), or SIDLite where libsidplayfp 3.x was built
  without libresidfp (Void). Sound through pw-cat, pacat or aplay.
- Play, pause, stop, next and previous tune and subtune, seeking, repeat one
  or all, shuffle, volume, per-voice mute for up to three chips, chip model
  and clock overrides.
- HVSC: song lengths from Songlengths.md5 (by path, new MD5 and old MD5) or
  Songlengths.txt, auto-advance at the length or after a default length,
  STIL comments for files, subtunes and folders, the HVSC path.
- Raster bars that follow the music, a chip view (note, waveform, pulse
  width, ADSR, gate, sync, ring, test, filter routing, envelope, an
  oscilloscope per voice), the filter panel and a piano roll, all decoded
  from the SID registers (getSidStatus).
- The library: folder tree, instant search over title, author, year and
  path, sorting, an index built on a worker thread and cached with file
  sizes and mtimes (60,000 files: first scan 0.55 s warm, later starts
  show the cached index at once).
- Playlist, favourites, history and named playlists (M3U); WAV export, and
  FLAC with flac or ffmpeg.
- The NIRUX music collection (Ogg Vorbis, titles from `nirudemo --songs`).
- The default player for .sid files (`audio/prs.sid`), set once by
  install.sh with the previous default recorded and restored by
  uninstall.sh. A second `nirusid FILE` hands the file to the open window.
- MPRIS (`org.mpris.MediaPlayer2.nirusid`) for NIRUBAR and media keys.
- Live NIRUX theme colours, a C64 frame, an 8x8 pixel font drawn for
  NIRUSID, and C64 colours as an option. Keyboard first, `?` shows all keys.
- First frame in about 15 ms, 14 MB idle, no CPU while paused or hidden.
- Tests: unit tests for the formats, databases, index, configuration and
  engine, and `tests/xvfb.sh` end to end in a private Xvfb.
