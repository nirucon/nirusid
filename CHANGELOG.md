# Changelog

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
