#!/usr/bin/env python3
"""Write a small HVSC-like test library: hand-assembled PSID tunes (no
copyrighted music), DOCUMENTS/Songlengths.md5 and DOCUMENTS/STIL.txt.

    tests/make-sid.py DIR

The 6502 player is the same as in src/sidfile.rs (tiny_psid): init sets the
volume, the envelopes and a steady triangle on voice 2; play alternates two
pulse notes on voice 1 every 16 frames. A per-tune byte changes the notes so
the files differ."""
import hashlib
import os
import sys


def psid(title, author, released, songs=1, ntsc=False, note=0x1C, rsid=False):
    h = bytearray(0x7C)
    h[0:4] = b"RSID" if rsid else b"PSID"
    h[4:6] = (2).to_bytes(2, "big")
    h[6:8] = (0x7C).to_bytes(2, "big")
    # load address 0: it is in the data
    h[10:12] = (0x1000).to_bytes(2, "big")  # init
    h[12:14] = (0 if rsid else 0x1040).to_bytes(2, "big")  # play
    h[14:16] = songs.to_bytes(2, "big")
    h[16:18] = (1).to_bytes(2, "big")
    h[18:22] = (2).to_bytes(4, "big")
    for at, s in ((0x16, title), (0x36, author), (0x56, released)):
        b = s.encode("latin-1")[:32]
        h[at:at + len(b)] = b
    clock = 2 if ntsc else 1
    h[0x76:0x78] = ((clock << 2) | (1 << 4)).to_bytes(2, "big")
    code = bytearray(0x80)
    init = bytes([
        0xA9, 0x0F, 0x8D, 0x18, 0xD4,  # LDA #$0F  STA $D418  volume 15
        0xA9, 0x09, 0x8D, 0x05, 0xD4,  # LDA #$09  STA $D405  attack 0, decay 9
        0xA9, 0xF0, 0x8D, 0x06, 0xD4,  # LDA #$F0  STA $D406  sustain 15, release 0
        0xA9, 0x08, 0x8D, 0x03, 0xD4,  # LDA #$08  STA $D403  pulse width 50 %
        0xA9, 0x00, 0x8D, 0x0C, 0xD4,  # LDA #$00  STA $D40C  voice 2 AD
        0xA9, 0xA0, 0x8D, 0x0D, 0xD4,  # LDA #$A0  STA $D40D  voice 2 SR
        0xA9, 0x08, 0x8D, 0x08, 0xD4,  # LDA #$08  STA $D408  voice 2 freq hi
        0xA9, 0x11, 0x8D, 0x0B, 0xD4,  # LDA #$11  STA $D40B  triangle + gate
        0x60,                          # RTS
    ])
    play = bytes([
        0xEE, 0x7F, 0x10,  # INC $107F   frame counter
        0xAD, 0x7F, 0x10,  # LDA $107F
        0x29, 0x10,        # AND #$10    every 16 frames
        0xF0, 0x04,        # BEQ +4
        0xA9, note,        # LDA #note   high note
        0xD0, 0x02,        # BNE +2
        0xA9, 0x0E,        # LDA #$0E    low note
        0x8D, 0x01, 0xD4,  # STA $D401   voice 1 freq hi
        0xA9, 0x41,        # LDA #$41    pulse + gate
        0x8D, 0x04, 0xD4,  # STA $D404
        0x60,              # RTS
    ])
    code[:len(init)] = init
    code[0x40:0x40 + len(play)] = play
    return bytes(h) + bytes([0x00, 0x10]) + bytes(code)


def main():
    root = sys.argv[1]
    tunes = [
        ("MUSICIANS/T/Tester_Tina/Tiny_Theme.sid", "Tiny Theme", "Tina Tester", "2026 Nirucon", 3, False, 0x1C),
        ("MUSICIANS/T/Tester_Tina/Second_Wind.sid", "Second Wind", "Tina Tester", "1987 Nirucon", 1, False, 0x1A),
        ("MUSICIANS/H/Hacker_Hal/Loader_Beat.sid", "Loader Beat", "Hal Hacker", "1985 Hackers", 2, True, 0x20),
        ("GAMES/A-F/Arcade_Thing.sid", "Arcade Thing", "Hal Hacker", "1984 Games Inc", 1, False, 0x18),
        ("DEMOS/0-9/Zero_Page.sid", "Zero Page", "Tina Tester", "1991 Demo Crew", 1, False, 0x22),
    ]
    lengths = {}
    for rel, title, author, rel_year, songs, ntsc, note in tunes:
        p = os.path.join(root, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        data = psid(title, author, rel_year, songs, ntsc, note)
        with open(p, "wb") as f:
            f.write(data)
        lengths[rel] = (hashlib.md5(data).hexdigest(), songs)
    os.makedirs(os.path.join(root, "DOCUMENTS"), exist_ok=True)
    with open(os.path.join(root, "DOCUMENTS", "Songlengths.md5"), "w") as f:
        f.write("; Test database written by tests/make-sid.py\n[Database]\n")
        for rel, (md5, songs) in sorted(lengths.items()):
            if rel.endswith("Zero_Page.sid"):
                continue  # unknown length: the default applies
            times = " ".join(["0:04.500", "0:20", "1:00"][:songs])
            f.write(f"; /{rel}\n{md5}={times}\n")
    with open(os.path.join(root, "DOCUMENTS", "STIL.txt"), "w") as f:
        f.write(
            "### Tester_Tina ####################################\n"
            "/MUSICIANS/T/Tester_Tina/\n"
            "COMMENT: Tina writes test tunes by hand.\n"
            "\n"
            "/MUSICIANS/T/Tester_Tina/Tiny_Theme.sid\n"
            "COMMENT: Assembled by hand for the NIRUSID tests, two notes\n"
            "         and a triangle.\n"
            "(#2)\n"
            "  TITLE: Cover Song (from A Game)\n"
            " ARTIST: Original Composer\n"
        )


if __name__ == "__main__":
    main()
