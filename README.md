# NIRUSID

A retro SID music player for the NIRUX desktop: Commodore 64 music through
libsidplayfp and reSIDfp, with raster bars, a chip view and the HVSC
databases.

**Status: alpha** · Part of the [NIRUX](https://github.com/nirucon/nirux) suite · [MIT License](LICENSE)

![NIRUSID](docs/screenshots/main.png)

More screenshots: [C64 colours](docs/screenshots/c64.png),
[settings](docs/screenshots/settings.png).

## About

NIRUSID is an optional NIRUX extra and the default player for `.sid` files on
a NIRUX desktop. It plays PSID and RSID tunes with the cycle exact
libsidplayfp engine and its reSIDfp chip emulation, reads the High Voltage
SID Collection (HVSC) song lengths and STIL comments, and shows what the
three voices of the SID chip are doing while the music plays. It draws its
own window on X11, follows the NIRUX theme live and starts in about 15 ms.

It also plays the eleven NIRUX chiptunes (Ogg Vorbis files, not SIDs) as a
collection of their own.

No music is included. Put your SID files, or the whole HVSC, in `~/Music/SID`.
The tunes in the tests are a few bytes of 6502 code written by hand for them.

## Features

- **Playback:** play, pause, stop, next and previous tune, next and previous
  subtune, seeking (forward runs the emulation on; backward starts the tune
  again and runs it to the place), repeat one or all, shuffle, volume.
- **HVSC song lengths:** auto-advance at the length from
  `DOCUMENTS/Songlengths.md5` (looked up by HVSC path, then by the MD5 of the
  file, the newer method, then by the older MD5 method), or after a default
  length (3 minutes, with a short fade) when it is unknown. The older
  `Songlengths.txt` works too. Play every subtune of a file in turn if you
  like.
- **STIL:** the comments of the tune, of each subtune (titles and artists of
  covers) and of its folder, from `DOCUMENTS/STIL.txt`.
- **Tune information:** title, author, released, format (PSID or RSID and the
  version), chips and their addresses, clock, model and flags, load, init and
  play addresses, subtunes, length and the HVSC path.
- **The chip at work:** raster bars that follow the music, and per voice the
  note, waveform, frequency, pulse width, ADSR with a sketch of the envelope,
  gate, sync, ring, test and filter routing, an envelope meter and an
  oscilloscope. The filter panel shows cutoff, resonance, mode, routing,
  voice 3 off and the volume. A piano roll shows the last four seconds of
  notes. 2SID and 3SID tunes get a tab per chip.
- **Mute** any voice of any chip (keys 1 to 9, or click the voice), chip
  model override (6581 or 8580) and clock override (PAL or NTSC).
- **Library:** the folder tree of the library, instant search by title,
  author, year and path across the whole collection, sorting by name, title,
  author or year. The index is built once on a worker thread and cached
  with the size and modification time of every file, so later starts show
  the library at once and only check the files again in the background.
- **Playlist, favourites and history** (M3U files), playlists saved under a
  name, reordering.
- **Export** the playing subtune to WAV, or FLAC when `flac` or `ffmpeg` is
  installed, with the current chip, clock and voice mutes (so single voices
  can be exported too).
- **NIRUX music:** the NIRUX chiptunes with their titles and descriptions
  from `nirudemo --songs`.
- **The default player for SID files:** `nirusid FILE.sid` plays it; a second
  `nirusid FILE.sid` hands the file to the window that is already open.
- **MPRIS**, so the NIRUBAR media module, NIRUWM's media keys and anything
  else that uses `playerctl` show and control NIRUSID.
- **NIRUX look:** live theme colours, a C64 frame, an optional blocky 8x8
  pixel font in the style of the C64 character set (drawn for NIRUSID), or
  the C64's own blue colours instead of the theme.
- Keyboard first, with mouse support; `?` or `F1` shows every key, drawn
  from the same table the keys are read from.
- No work while hidden or paused: the window only draws while music plays
  and it is visible.

## Requirements

- Linux with an X11 session (Debian, Arch or Void, as NIRUX).
- libsidplayfp 2.6 or newer (Ubuntu 24.04 has 2.6, Debian 13 has 2.12, Arch
  and Void have 3.1). NIRUX installs it already; `install.sh` installs the
  development files when they are missing.
- For building: Rust 1.85 or newer, a C++ compiler and pkg-config.
- For sound, one of `pw-cat` (PipeWire), `pacat` (PulseAudio or
  pipewire-pulse) or `aplay` (ALSA).
- Optional: `flac` or `ffmpeg` for FLAC export, `nirudemo` for the NIRUX
  music titles, a session D-Bus for MPRIS.

## Installation

### With NIRUX

```sh
nirux extras install nirusid
nirux extras update            # later, for the extras you selected
```

NIRUX downloads the pinned source of a NIRUSID release, verifies it and runs
its `install.sh`, which builds NIRUSID on the computer. In NIRUX,
`nirux manual extras` has the short tour.

### Standalone

```sh
git clone https://github.com/nirucon/nirusid
cd nirusid
./install.sh                   # asks before installing build packages
./install.sh --yes             # installs them without asking
./install.sh --no-deps         # never installs system packages
./install.sh --no-default      # leaves the default player for .sid files alone
```

What `install.sh` does:

1. Installs the missing build packages with the distribution's package
   manager and `sudo` (after asking, or at once with `--yes` or when NIRUX
   sets `NIRUX_ASSUME_YES=1`):

   | Distribution | Packages |
   |---|---|
   | Debian, Ubuntu | `libsidplayfp-dev pkg-config g++ cargo` |
   | Arch | `libsidplayfp pkgconf gcc rust` |
   | Void | `libsidplayfp-devel pkg-config gcc cargo` |

2. Builds with `cargo build --release --locked` and installs
   `~/.local/bin/nirusid`, the icon and
   `~/.local/share/applications/nirusid.desktop`.
3. Makes NIRUSID the default for `audio/prs.sid` (the type shared-mime-info
   gives `.sid` and `.psid` files) and `audio/x-sid` with `xdg-mime`, once,
   and writes what opened them before to
   `~/.local/share/nirusid/mime-default-before`. A player you choose
   afterwards is kept on updates; `uninstall.sh` puts the old one back.

## Usage

```sh
nirusid                        # open the window
nirusid tune.sid               # play a file (in the open window, if there is one)
nirusid --new-window tune.sid  # always a new window
nirusid --info tune.sid        # header, HVSC lengths and STIL entry as text
nirusid --scan                 # build the library index in the terminal
nirusid --version
```

| Key | Action |
|---|---|
| `Space`, `x`, `c` | Play or pause (`x` restarts, `c` pauses) |
| `v` | Stop |
| `Enter` | Play the selected tune, open a folder |
| `n` `b` / `p` `z` | Next / previous tune |
| `]` `.` / `[` `,` | Next / previous subtune |
| `Left` / `Right` | Seek 5 seconds (`Shift`: 30 seconds) |
| `+` / `-` | Volume |
| `1` `2` `3` | Mute a voice of chip 1 (`4` to `9`: chips 2 and 3) |
| `0` | All voices on |
| `k` | Show the next chip of a 2SID or 3SID tune |
| `m` / `t` | Chip model auto, 6581, 8580 / clock auto, PAL, NTSC |
| `r` / `s` | Repeat off, all, one / shuffle |
| `Tab` / `Shift+Tab` | Next / previous view |
| `/` or `Ctrl+F` | Search the whole library |
| `Backspace` | Up one folder |
| `o` | Sort by name, title, author or year |
| `g` | Go to the playing tune |
| `a` / `A` | Add the selected / playing tune to the playlist |
| `f` | Favourite on or off |
| `Delete` | Remove from the playlist, favourites or history |
| `Shift+Up` / `Shift+Down` | Move in the playlist |
| `Ctrl+S` | Save the playlist under a name |
| `e` / `E` | Export the subtune to WAV / FLAC |
| `F2` | Settings |
| `F3` / `F4` | Chip view on or off / pixel font on or off |
| `F5` | Rescan the library |
| `?` or `F1` | All keys (in the search and in a name `?` types, `F1` shows the keys) |
| `Esc` | Close the top layer: the help, settings, a name, the search |
| `q`, `Ctrl+Q` or `Ctrl+W` | Quit |

The media keys work while the window has the focus and, through MPRIS,
everywhere NIRUWM binds them to `playerctl`.

Mouse: click to select, double-click to play, right-click adds to the
playlist, the wheel scrolls, click the progress bar to seek, click a voice
to mute it, and click the badges at the top to change repeat, shuffle, model
and clock.

The views are Library (the folders), Search, Playlist, Favourites, History,
NIRUX music and every saved playlist. Playing from a view makes that view
the queue that next, previous and shuffle follow.

## Configuration

`~/.config/nirusid/config.toml`; every key is optional, and `F2` changes the
common ones from the window.

| Key | Default | Meaning |
|---|---|---|
| `library` | `"~/Music/SID"` | The library folder (HVSC or any folder of .sid files) |
| `default_length` | `180` | Seconds to play a subtune whose length is unknown |
| `play_all_subtunes` | `false` | Play every subtune of a file before the next file |
| `repeat` | `"off"` | `off`, `one` or `all` |
| `shuffle` | `false` | Shuffle the queue |
| `volume` | `85` | 0 to 100 |
| `chip_model` | `"auto"` | `auto`, `6581` or `8580` |
| `clock` | `"auto"` | `auto`, `pal` or `ntsc` |
| `resample` | `false` | reSIDfp's resampling filter (finer treble, more CPU) |
| `fps` | `30` | Frames per second of the animation while playing (10 to 60) |
| `font` | `"petscii"` | `petscii` for the pixel font in headings and the chip view, `ttf` for the theme font |
| `palette` | `"theme"` | `theme` for the live NIRUX colours, `c64` for the C64's blues |
| `visuals` | `true` | Raster bars, chip view and piano roll |
| `export_dir` | `"~/Music/NIRUSID"` | Where exports go |
| `audio` | `""` | A shell command that reads 16-bit stereo PCM on stdin (`%r` is the rate) instead of pw-cat, pacat or aplay |
| `av_delay_ms` | `60` | How far the pictures lag the emulation, to match the audio buffers |
| `kernal_rom`, `basic_rom`, `chargen_rom` | `""` | C64 ROM images for RSID tunes that need them; by default `~/.local/share/sidplayfp/kernal`, `basic` and `chargen` are used when present |

Colours come from the active NIRUX theme (`_NIRUWM_THEME` on the root window,
`~/.config/niruwm/`), and change as soon as the theme does.

## Files and paths

| Path | Purpose |
|---|---|
| `~/.local/bin/nirusid` | The program |
| `~/.config/nirusid/config.toml` | Settings |
| `~/.local/share/nirusid/playlist.m3u` | The playlist |
| `~/.local/share/nirusid/favourites.m3u`, `history.m3u` | Favourites and history |
| `~/.local/share/nirusid/playlists/NAME.m3u` | Saved playlists |
| `~/.local/share/nirusid/mime-default-before` | What opened SID files before NIRUSID |
| `~/.cache/nirusid/index-*.bin` | The library index (one per library folder) |
| `$XDG_RUNTIME_DIR/nirusid.sock` | Hands files to the open window |
| `~/.local/share/nirux/music/nirux-N-key.ogg` | The NIRUX music (installed by NIRUX) |

A subtune other than the first is kept in a `#NIRUSID subtune=N` line before
the path in the M3U files; other players ignore it.

## How it works

- **Engine.** A thin C++ shim (`shim/shim.cpp`, built with the `cc` crate)
  gives Rust a C interface to libsidplayfp and its reSIDfp builder, linked
  from the system through pkg-config. It covers both library generations:
  `play(buffer, count)` and `fastForward` up to 2.14, and `play(cycles)` with
  `mix()` from 2.15 and in 3.x. NIRUSID's own HVSC MD5 (both methods) is
  checked against libsidplayfp's in the tests.
- **reSIDfp or SIDLite.** Since 3.0 libsidplayfp has reSIDfp only when it is
  built with the separate libresidfp. Void's libsidplayfp 3.1.2 is built
  without it and has only SIDLite, a lighter emulation, so NIRUSID uses
  SIDLite there; Arch, Debian and Ubuntu have reSIDfp. `nirusid --version`
  shows which one a build uses.
- **Registers.** `sidplayfp::getSidStatus` (libsidplayfp 2.2 and newer)
  returns the last value written to each of the 32 registers of each chip.
  After every 10 ms block NIRUSID stores those registers with the block's
  position in the stream. Note, waveform, pulse width, ADSR, gate, sync,
  ring, test and the filter routing are decoded from them. The analogue
  output of each voice and the envelope level are not readable, so a small
  ADSR model follows the gate bit with the data sheet rates, and the
  oscilloscopes draw the selected waveform at that level. They are a
  picture of what the registers ask for, not a recording of each voice.
- **Mute.** libsidplayfp's documentation says `mute(chip, voice, true)`
  unmutes, but the library hands the flag to the emulation as "muted" (seen
  in 2.6 and in the 3.x source). NIRUSID measures which it is once per run
  with its built-in test tune. With libsidplayfp 2.x a mute takes effect at
  the voice's next note (its next control register write).
- **Sound.** The 16-bit stereo output goes to `pw-cat`, `pacat` or `aplay` on
  a pipe of about 90 ms, the way NIRUAMP plays its sounds through the
  system's own tools. The blocking write paces the emulation; the pictures
  are shown with the delay of the pipe and the sink, so they match what is
  heard. Paused, the player thread sleeps, and after 5 seconds it closes the
  sound stream.
- **Window.** The NIRU X11 toolkit of NIRUFM and NIRUGAME: one window, a
  software canvas sent with MIT-SHM, `poll()` on the X connection, an eventfd
  and inotify on the theme. While music plays and the window is visible,
  only the moving parts are redrawn and sent; when it is unmapped, covered,
  on another workspace or paused, nothing is drawn at all.

## Performance

Measured in Xvfb on yggdrasil (Intel i7-1165G7, power saving), release build.

| | |
|---|---|
| First frame | 13 to 15 ms (no library, 5 tunes, or 60,000 tunes from the cache) |
| Memory, idle | 14 MB; 43 MB with a 60,000-tune index |
| Memory, playing | about 22 MB more (reSIDfp's chip model tables) |
| CPU, stopped or paused | 0 |
| CPU, playing, window visible (30 fps) | window 5 %, emulation 14 % of one core |
| CPU, playing, window hidden | emulation only, 14 % |
| Emulation alone at full clock | 10 s of music in 0.48 s (about 5 % of one core) |
| First scan, 60,000 files (warm disk cache) | 0.55 s on a worker thread; the window stays responsive |
| Later starts | the cached index (8 MB) is shown 56 ms after start; the files are checked again in 0.25 s |
| Search, 60,000 tunes | 4 to 8 ms per key |
| Binary | 3.0 MB |

The 60,000-tune numbers come from a generated library of that size (made of
the hand-written test tune); a cold USB disk makes the first scan slower,
never the window.

## Troubleshooting

- **No sound:** check that `pw-cat`, `pacat` or `aplay` is installed; the
  footer shows the error otherwise. `audio = "aplay -q -t raw -f S16_LE -c 2 -r %r -"`
  in the configuration picks a sink by hand.
- **Lengths are 3:00 with a question mark:** the tune is not in
  `DOCUMENTS/Songlengths.md5` below the library folder (or the HVSC was
  unpacked one level deeper; `C64Music/DOCUMENTS` is found too).
- **An RSID tune does not start:** some need the real C64 ROMs; put `kernal`,
  `basic` and `chargen` in `~/.local/share/sidplayfp/`.
- **The library looks old:** `F5` rescans it, `nirusid --scan` rebuilds the
  index in the terminal.
- **NIRUPANEL does not show NIRUSID:** the panel in NIRULAUNCHER reads NPLAY's
  control socket only. NIRUBAR's media module uses MPRIS and shows it.

## Uninstall

With NIRUX: `nirux extras uninstall nirusid` (add `--purge` to remove the
data too) runs the uninstaller of the pinned release.

```sh
./uninstall.sh            # keeps settings, playlists, favourites and history
./uninstall.sh --purge    # removes those and the index cache too
```

It removes the program, the desktop entry and the icon, and gives SID files
back to the player that opened them before, unless you chose another one
since. Your music is never touched.

## Building from source

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
tests/xvfb.sh target/release/nirusid          # end-to-end GUI test in Xvfb
```

The unit tests cover PSID and RSID headers, both HVSC MD5 methods (against
libsidplayfp's own), Songlengths and STIL parsing, the index, its cache and
search, the configuration, the playlists, the register decoding, the
envelope model, playing and muting the test tune, and WAV export.
`tests/xvfb.sh` runs the program in a private Xvfb with `HOME` and every XDG
folder in a temporary directory, and a library written by
`tests/make-sid.py`. It needs Xvfb, xdotool and python3; ffmpeg and
dbus-daemon add the Ogg and MPRIS checks.

## Status, disclaimer and how it's made

**Status: alpha.** It plays, browses and exports on my machines and passes
its tests; it has not lived with a full HVSC for long yet, and the look will
still change.

NIRUX and every niru* project are made by me, Nicklas Rudolfsson
([@nirucon](https://github.com/nirucon)), for me. They are tailored to my own
needs, preferences and workflows, on my own machines. If they fit yours too,
that's a nice bonus.

- **Free and open source.** Anyone is free to use, study, change and share
  it under the [MIT License](LICENSE).
- **No guarantees.** There is no warranty of any kind. Use it at your own
  risk, read what you install and keep backups of anything that matters.
- **How it's made.** Some of these projects I built from scratch by hand. In
  more recent releases I have used Claude, Anthropic's AI, to do much of the
  heavy lifting under my direction: I decide what to build and how it should
  behave, and I test it on my own machines. It saves me a lot of time, and
  the result is quite OK.
- **Alpha, beta, dev, and maybe forever.** Most things here are alpha, beta
  or dev, and may stay that way. Maybe one day there will be a real stable
  release, but given how fast development moves, and how I am as a person,
  maybe never :)

| Label | Meaning |
|---|---|
| dev | Under active construction; may not build, install or work yet. |
| alpha | Works on my machines, but incomplete or rough; expect breaking changes. |
| beta | In daily use on my machines and mostly complete; rough edges remain. |

## License

MIT License, see [LICENSE](LICENSE). Copyright (c) 2026 Nicklas Rudolfsson.

NIRUSID links libsidplayfp, which is licensed under the GNU General Public
License, version 2 or later. The MIT License is compatible with the GPL, so
NIRUSID's own code stays MIT, and a built `nirusid` program, as a whole
together with libsidplayfp, falls under the terms of the GPL version 2 or
later. The project publishes source only (every computer builds its own
program), so the source of everything in it is always available; whoever
passes on a built binary passes it on under the GPL.

The pixel font, the icon and the test tunes are made for NIRUSID. NIRUSID is
not affiliated with the HVSC, libsidplayfp or Commodore.
