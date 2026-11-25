//! PSID and RSID headers (the SIDPLAY file format, versions 1 to 4) and the
//! two HVSC fingerprints used to look tunes up in Songlengths.
//!
//! All header fields are big-endian. Text fields are 32 bytes of Latin-1,
//! padded with zeros. The C64 data starts at `data_offset`; when the header's
//! load address is 0, its first two bytes are the load address (little-endian).
use md5::{Digest, Md5};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    Unknown,
    Pal,
    Ntsc,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Unknown,
    Mos6581,
    Mos8580,
    Any,
}

impl Model {
    fn from_bits(b: u16) -> Model {
        match b & 3 {
            1 => Model::Mos6581,
            2 => Model::Mos8580,
            3 => Model::Any,
            _ => Model::Unknown,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Model::Unknown => "unknown",
            Model::Mos6581 => "6581",
            Model::Mos8580 => "8580",
            Model::Any => "6581/8580",
        }
    }
}

impl Clock {
    pub fn label(self) -> &'static str {
        match self {
            Clock::Unknown => "unknown",
            Clock::Pal => "PAL",
            Clock::Ntsc => "NTSC",
            Clock::Any => "PAL/NTSC",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub rsid: bool,
    pub version: u16,
    pub data_offset: u16,
    /// The effective load address (from the data when the header says 0).
    pub load: u16,
    pub init: u16,
    pub play: u16,
    pub songs: u16,
    pub start_song: u16,
    pub speed: u32,
    pub title: String,
    pub author: String,
    pub released: String,
    pub flags: u16,
    pub clock: Clock,
    /// One entry per chip: the first, then the second and third if present.
    pub models: Vec<Model>,
    /// Base addresses of every chip, the first is always $D400.
    pub chip_bases: Vec<u16>,
    pub start_page: u8,
    pub page_length: u8,
    /// Length of the C64 data (without the embedded load address).
    pub c64_len: usize,
}

pub const MAX_SONGS: u16 = 256;

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

/// Latin-1 text up to the first NUL.
pub fn latin1(b: &[u8]) -> String {
    b.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as char)
        .collect::<String>()
        .trim()
        .to_string()
}

fn sid_address(b: u8) -> Option<u16> {
    // $D420-$D7E0 and $DE00-$DFE0, even values only.
    let valid = b & 1 == 0 && ((0x42..=0x7f).contains(&b) || (0xe0..=0xfe).contains(&b));
    valid.then_some(0xd000 | ((b as u16) << 4))
}

impl Header {
    /// Parse a header. Only the first 0x7c bytes (plus the embedded load
    /// address) are needed, so the library scan reads little of each file.
    pub fn parse(b: &[u8]) -> Result<Header, String> {
        if b.len() < 0x76 {
            return Err("too short for a SID header".into());
        }
        let rsid = match &b[0..4] {
            b"PSID" => false,
            b"RSID" => true,
            _ => return Err("not a PSID or RSID file".into()),
        };
        let version = be16(b, 4);
        if !(1..=4).contains(&version) || (rsid && version < 2) {
            return Err(format!("unsupported header version {version}"));
        }
        let data_offset = be16(b, 6);
        if (version == 1 && data_offset != 0x76) || (version >= 2 && data_offset != 0x7c) {
            return Err(format!("bad data offset 0x{data_offset:x}"));
        }
        if b.len() < data_offset as usize {
            return Err("truncated header".into());
        }
        let mut load = be16(b, 8);
        let init = be16(b, 10);
        let play = be16(b, 12);
        let songs = be16(b, 14);
        let start_song = be16(b, 16);
        let speed = u32::from_be_bytes([b[18], b[19], b[20], b[21]]);
        let (mut flags, mut start_page, mut page_length) = (0u16, 0u8, 0u8);
        let (mut second, mut third) = (0u8, 0u8);
        if version >= 2 {
            flags = be16(b, 0x76);
            start_page = b[0x78];
            page_length = b[0x79];
            if version >= 3 {
                second = b[0x7a];
            }
            if version >= 4 {
                third = b[0x7b];
            }
        }
        let mut c64_offset = data_offset as usize;
        if load == 0 {
            if b.len() < c64_offset + 2 {
                return Err("missing load address".into());
            }
            load = u16::from_le_bytes([b[c64_offset], b[c64_offset + 1]]);
            c64_offset += 2;
        }
        if songs == 0 {
            return Err("no songs".into());
        }
        let clock = if version >= 2 {
            match (flags >> 2) & 3 {
                1 => Clock::Pal,
                2 => Clock::Ntsc,
                3 => Clock::Any,
                _ => Clock::Unknown,
            }
        } else {
            Clock::Unknown
        };
        let first = if version >= 2 {
            Model::from_bits(flags >> 4)
        } else {
            Model::Unknown
        };
        let mut models = vec![first];
        let mut chip_bases = vec![0xd400];
        if let Some(a) = sid_address(second) {
            chip_bases.push(a);
            // An unknown model of a further chip means "the same as the first".
            let m = Model::from_bits(flags >> 6);
            models.push(if m == Model::Unknown { first } else { m });
            if let Some(a3) = sid_address(third) {
                if a3 != a {
                    chip_bases.push(a3);
                    let m = Model::from_bits(flags >> 8);
                    models.push(if m == Model::Unknown { first } else { m });
                }
            }
        }
        Ok(Header {
            rsid,
            version,
            data_offset,
            load,
            init,
            play,
            songs,
            start_song: if start_song == 0 || start_song > songs {
                1
            } else {
                start_song
            },
            speed,
            title: latin1(&b[0x16..0x36]),
            author: latin1(&b[0x36..0x56]),
            released: latin1(&b[0x56..0x76]),
            flags,
            clock,
            models,
            chip_bases,
            start_page,
            page_length,
            c64_len: b.len().saturating_sub(c64_offset),
        })
    }

    /// "PSID v2", "RSID v3".
    pub fn format(&self) -> String {
        format!(
            "{} v{}",
            if self.rsid { "RSID" } else { "PSID" },
            self.version
        )
    }

    /// The flag bits in words.
    pub fn flag_words(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.flags & 1 != 0 {
            out.push(if self.rsid { "BASIC" } else { "MUS" });
        }
        if !self.rsid && self.flags & 2 != 0 {
            out.push("PlaySID specific");
        }
        if self.rsid && self.flags & 2 != 0 {
            out.push("BASIC");
        }
        out
    }

    /// The speed of one song (1-based): true for CIA timer, false for VBI.
    pub fn cia_speed(&self, song: u16) -> bool {
        if self.rsid {
            return true;
        }
        let bit = (song.max(1) - 1).min(31);
        self.speed >> bit & 1 != 0
    }

    /// True when the tune needs more than one chip.
    pub fn multi_sid(&self) -> bool {
        self.chip_bases.len() > 1
    }
}

/// The new HVSC fingerprint (Songlengths.md5 since HVSC 68): the MD5 of the
/// whole file.
pub fn md5_new(file: &[u8]) -> [u8; 16] {
    Md5::digest(file).into()
}

/// The old HVSC fingerprint (Songlengths.txt, libsidplayfp's createMD5):
/// the C64 data, init, play and song count (little-endian), the speed of
/// every song (0 for VBI, 60 for CIA), and a 2 for NTSC tunes only.
pub fn md5_old(file: &[u8]) -> Result<[u8; 16], String> {
    let h = Header::parse(file)?;
    let start = file.len() - h.c64_len;
    let mut m = Md5::new();
    m.update(&file[start..]);
    m.update(h.init.to_le_bytes());
    m.update(h.play.to_le_bytes());
    let songs = h.songs.min(MAX_SONGS);
    m.update(songs.to_le_bytes());
    for s in 1..=songs {
        m.update([if h.cia_speed(s) { 60u8 } else { 0u8 }]);
    }
    if h.clock == Clock::Ntsc {
        m.update([2u8]);
    }
    Ok(m.finalize().into())
}

pub fn hex(d: &[u8; 16]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn parse_hex16(s: &str) -> Option<[u8; 16]> {
    let s = s.trim();
    if s.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

// ------------------------------------------------------------- fixture

/// A tiny PSID with a hand-assembled 6502 player (see `tests/make-sid.py`
/// for the same tune with comments). `songs` subtunes, voice 1 pulse
/// alternating two notes, voice 2 a steady triangle.
pub fn tiny_psid(version: u16, songs: u16, ntsc: bool, title: &str) -> Vec<u8> {
    let offset = if version == 1 { 0x76 } else { 0x7c };
    let mut b = vec![0u8; offset];
    b[0..4].copy_from_slice(b"PSID");
    b[4..6].copy_from_slice(&version.to_be_bytes());
    b[6..8].copy_from_slice(&(offset as u16).to_be_bytes());
    // load 0: the address is in the data.
    b[10..12].copy_from_slice(&0x1000u16.to_be_bytes());
    b[12..14].copy_from_slice(&0x1040u16.to_be_bytes());
    b[14..16].copy_from_slice(&songs.to_be_bytes());
    b[16..18].copy_from_slice(&1u16.to_be_bytes());
    b[18..22].copy_from_slice(&0b10u32.to_be_bytes());
    for (at, s) in [
        (0x16, title),
        (0x36, "NIRUSID Tests"),
        (0x56, "2026 Nirucon"),
    ] {
        b[at..at + s.len()].copy_from_slice(s.as_bytes());
    }
    if version >= 2 {
        let clock = if ntsc { 2 } else { 1 };
        let flags: u16 = (clock << 2) | (1 << 4);
        b[0x76..0x78].copy_from_slice(&flags.to_be_bytes());
    }
    b.extend_from_slice(&[0x00, 0x10]);
    b.extend_from_slice(&tiny_code());
    b
}

pub fn tiny_code() -> Vec<u8> {
    let mut c = vec![0u8; 0x80];
    let init: &[u8] = &[
        0xa9, 0x0f, 0x8d, 0x18, 0xd4, // LDA #$0F  STA $D418  volume
        0xa9, 0x09, 0x8d, 0x05, 0xd4, // LDA #$09  STA $D405  AD voice 1
        0xa9, 0xf0, 0x8d, 0x06, 0xd4, // LDA #$F0  STA $D406  SR voice 1
        0xa9, 0x08, 0x8d, 0x03, 0xd4, // LDA #$08  STA $D403  PW 50 %
        0xa9, 0x00, 0x8d, 0x0c, 0xd4, // LDA #$00  STA $D40C  AD voice 2
        0xa9, 0xa0, 0x8d, 0x0d, 0xd4, // LDA #$A0  STA $D40D  SR voice 2
        0xa9, 0x08, 0x8d, 0x08, 0xd4, // LDA #$08  STA $D408  freq hi voice 2
        0xa9, 0x11, 0x8d, 0x0b, 0xd4, // LDA #$11  STA $D40B  triangle + gate
        0x60, // RTS
    ];
    c[..init.len()].copy_from_slice(init);
    let play: &[u8] = &[
        0xee, 0x7f, 0x10, // INC $107F    frame counter
        0xad, 0x7f, 0x10, // LDA $107F
        0x29, 0x10, //       AND #$10     every 16 frames
        0xf0, 0x04, //       BEQ +4
        0xa9, 0x1c, //       LDA #$1C     high note
        0xd0, 0x02, //       BNE +2
        0xa9, 0x0e, //       LDA #$0E     low note
        0x8d, 0x01, 0xd4, // STA $D401    freq hi voice 1
        0xa9, 0x41, //       LDA #$41     pulse + gate
        0x8d, 0x04, 0xd4, // STA $D404
        0x60, //             RTS
    ];
    c[0x40..0x40 + play.len()].copy_from_slice(play);
    c
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub use super::{tiny_code, tiny_psid};

    #[test]
    fn parses_a_v2_header() {
        let f = tiny_psid(2, 3, false, "Tiny Tune");
        let h = Header::parse(&f).unwrap();
        assert!(!h.rsid);
        assert_eq!(h.format(), "PSID v2");
        assert_eq!((h.load, h.init, h.play), (0x1000, 0x1000, 0x1040));
        assert_eq!((h.songs, h.start_song), (3, 1));
        assert_eq!(h.title, "Tiny Tune");
        assert_eq!(h.author, "NIRUSID Tests");
        assert_eq!(h.released, "2026 Nirucon");
        assert_eq!(h.clock, Clock::Pal);
        assert_eq!(h.models, vec![Model::Mos6581]);
        assert_eq!(h.chip_bases, vec![0xd400]);
        assert_eq!(h.c64_len, 0x80);
        assert!(!h.cia_speed(1));
        assert!(h.cia_speed(2));
    }

    #[test]
    fn parses_v1_rsid_and_multi_sid() {
        let f = tiny_psid(1, 1, false, "Old");
        let h = Header::parse(&f).unwrap();
        assert_eq!(h.version, 1);
        assert_eq!(h.clock, Clock::Unknown);
        let mut r = tiny_psid(4, 1, true, "Three");
        r[0..4].copy_from_slice(b"RSID");
        r[0x0c..0x0e].copy_from_slice(&[0, 0]);
        r[0x7a] = 0x42; // second SID at $D420
        r[0x7b] = 0xe0; // third at $DE00
        let flags: u16 = (2 << 2) | (2 << 4) | (1 << 6);
        r[0x76..0x78].copy_from_slice(&flags.to_be_bytes());
        let h = Header::parse(&r).unwrap();
        assert!(h.rsid);
        assert_eq!(h.format(), "RSID v4");
        assert_eq!(h.clock, Clock::Ntsc);
        assert_eq!(h.chip_bases, vec![0xd400, 0xd420, 0xde00]);
        assert_eq!(
            h.models,
            vec![Model::Mos8580, Model::Mos6581, Model::Mos8580]
        );
        assert!(h.cia_speed(1));
        // Odd or out-of-range addresses mean "no further chip".
        r[0x7a] = 0x43;
        assert_eq!(Header::parse(&r).unwrap().chip_bases.len(), 1);
    }

    #[test]
    fn rejects_garbage() {
        assert!(Header::parse(b"PSID").is_err());
        let mut f = tiny_psid(2, 1, false, "x");
        f[0] = b'X';
        assert!(Header::parse(&f).is_err());
        let mut f = tiny_psid(2, 1, false, "x");
        f[6] = 0x99;
        assert!(Header::parse(&f).is_err());
        let mut f = tiny_psid(2, 1, false, "x");
        f[14..16].copy_from_slice(&[0, 0]);
        assert!(Header::parse(&f).is_err());
    }

    #[test]
    fn latin1_text_is_decoded() {
        let mut f = tiny_psid(2, 1, false, "");
        f[0x16..0x1b].copy_from_slice(&[b'S', 0xf6, b'd', b'e', b'r']);
        assert_eq!(Header::parse(&f).unwrap().title, "Söder");
    }

    #[test]
    fn md5_methods_differ_and_follow_the_rules() {
        let pal = tiny_psid(2, 2, false, "A");
        let ntsc = tiny_psid(2, 2, true, "A");
        let renamed = tiny_psid(2, 2, false, "Another title");
        // The old method ignores the text fields, the new one does not.
        assert_eq!(md5_old(&pal).unwrap(), md5_old(&renamed).unwrap());
        assert_ne!(md5_new(&pal), md5_new(&renamed));
        // Only NTSC changes the old fingerprint.
        assert_ne!(md5_old(&pal).unwrap(), md5_old(&ntsc).unwrap());
        // A PAL v2 tune and the same tune as v1 share the old fingerprint.
        let v1 = tiny_psid(1, 2, false, "A");
        assert_eq!(md5_old(&pal).unwrap(), md5_old(&v1).unwrap());
        assert_eq!(hex(&md5_new(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(parse_hex16(&hex(&md5_new(&pal))), Some(md5_new(&pal)));
    }
}
