//! libsidplayfp with reSIDfp through the C shim in `shim/shim.cpp`.
use std::ffi::{c_char, c_int, c_uint, CStr};

#[repr(C)]
struct NsPlayer {
    _private: [u8; 0],
}

extern "C" {
    fn ns_new() -> *mut NsPlayer;
    fn ns_free(p: *mut NsPlayer);
    fn ns_error(p: *const NsPlayer) -> *const c_char;
    fn ns_version() -> *const c_char;
    fn ns_engine() -> *const c_char;
    fn ns_set_roms(p: *mut NsPlayer, kernal: *const u8, basic: *const u8, chargen: *const u8);
    fn ns_load(
        p: *mut NsPlayer,
        data: *const u8,
        len: u32,
        song: c_uint,
        model: c_int,
        clock: c_int,
        rate: u32,
        resample: c_int,
    ) -> c_uint;
    fn ns_play(p: *mut NsPlayer, buf: *mut i16, frames: u32) -> u32;
    fn ns_skip_to(p: *mut NsPlayer, ms: u32) -> c_int;
    fn ns_regs(p: *mut NsPlayer, chip: c_uint, out32: *mut u8) -> c_int;
    fn ns_mute(p: *mut NsPlayer, chip: c_uint, voice: c_uint, enable: c_int);
    fn ns_time_ms(p: *const NsPlayer) -> u32;
    fn ns_chips(p: *const NsPlayer) -> c_int;
    fn ns_chip_base(p: *const NsPlayer, i: c_uint) -> c_uint;
    fn ns_md5(p: *mut NsPlayer, newer: c_int, out: *mut c_char) -> c_int;
}

static MUTE_SENSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Whether `sidplayfp::mute(chip, voice, true)` leaves the voice audible.
/// The documentation says so, but libsidplayfp passes it on to the
/// emulation as "muted" (seen in 2.6 and in the 3.x source). Measured once per process with the built-in test
/// tune (about 5 ms of emulation): mute its only voice and listen.
pub fn mute_flag_is_audible() -> bool {
    *MUTE_SENSE.get_or_init(|| {
        let tune = crate::sidfile::tiny_psid(2, 1, false, "calibrate");
        let Ok(mut e) = Engine::new() else {
            return true;
        };
        let o = LoadOpts {
            rate: 22050,
            ..Default::default()
        };
        if e.load(&tune, 1, o).is_err() {
            return true;
        }
        for v in 0..3 {
            unsafe { ns_mute(e.p, 0, v, 0) };
        }
        // Let the output filter settle, then measure the swing.
        let mut buf = vec![0i16; 22050];
        let _ = e.play(&mut buf);
        let tail = &mut buf[..8820];
        let _ = e.play(tail);
        let swing =
            *tail.iter().max().unwrap_or(&0) as i32 - *tail.iter().min().unwrap_or(&0) as i32;
        // enable=false silenced it (a muted chip settles below a few
        // hundred, one audible voice swings by thousands): the flag
        // means "audible".
        swing < 3000
    })
}

/// The libsidplayfp version NIRUSID was built against.
pub fn library_version() -> String {
    unsafe { CStr::from_ptr(ns_version()) }
        .to_string_lossy()
        .into_owned()
}

/// The SID emulation of this build: "reSIDfp", or "SIDLite" where the
/// distribution's libsidplayfp 3.x was built without libresidfp.
pub fn emulation() -> String {
    unsafe { CStr::from_ptr(ns_engine()) }
        .to_string_lossy()
        .into_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LoadOpts {
    /// 0 auto, 1 6581, 2 8580.
    pub model: i32,
    /// 0 auto, 1 PAL, 2 NTSC.
    pub clock: i32,
    pub rate: u32,
    pub resample: bool,
}

/// One emulated C64. Not shared between threads; it may move to one.
pub struct Engine {
    p: *mut NsPlayer,
    pub chips: usize,
}

// The engine is only ever used by the thread that owns it.
unsafe impl Send for Engine {}

#[derive(Debug, Default)]
pub struct Roms {
    pub kernal: Option<Vec<u8>>,
    pub basic: Option<Vec<u8>>,
    pub chargen: Option<Vec<u8>>,
}

impl Roms {
    /// ROM images from the configuration or sidplayfp's usual place,
    /// `~/.local/share/sidplayfp/{kernal,basic,chargen}`. Wrong sizes are
    /// ignored, so libsidplayfp's own replacements are used.
    pub fn find(cfg: &crate::config::Config) -> Roms {
        let base = crate::config::data_home().join("sidplayfp");
        let get = |set: &str, name: &str, size: usize| {
            let p = if set.is_empty() {
                base.join(name)
            } else {
                crate::config::expand(set)
            };
            std::fs::read(p).ok().filter(|b| b.len() == size)
        };
        Roms {
            kernal: get(&cfg.kernal_rom, "kernal", 8192),
            basic: get(&cfg.basic_rom, "basic", 8192),
            chargen: get(&cfg.chargen_rom, "chargen", 4096),
        }
    }
}

impl Engine {
    pub fn new() -> Result<Engine, String> {
        let p = unsafe { ns_new() };
        if p.is_null() {
            return Err("could not create the SID engine".into());
        }
        Ok(Engine { p, chips: 0 })
    }

    fn error(&self) -> String {
        unsafe { CStr::from_ptr(ns_error(self.p)) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn set_roms(&mut self, roms: &Roms) {
        let ptr = |r: &Option<Vec<u8>>| r.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        unsafe {
            ns_set_roms(
                self.p,
                ptr(&roms.kernal),
                ptr(&roms.basic),
                ptr(&roms.chargen),
            )
        };
    }

    /// Load a tune and select a subtune (1-based; 0 is the start song).
    /// Returns the subtune that plays.
    pub fn load(&mut self, data: &[u8], song: u16, o: LoadOpts) -> Result<u16, String> {
        let n = unsafe {
            ns_load(
                self.p,
                data.as_ptr(),
                data.len() as u32,
                song as c_uint,
                o.model,
                o.clock,
                o.rate,
                o.resample as c_int,
            )
        };
        if n == 0 {
            return Err(self.error());
        }
        self.chips = unsafe { ns_chips(self.p) }.clamp(1, 3) as usize;
        Ok(n as u16)
    }

    /// Fill `buf` (interleaved stereo, an even length). Returns the
    /// samples produced; an error when the emulation stopped.
    pub fn play(&mut self, buf: &mut [i16]) -> Result<usize, String> {
        let frames = (buf.len() / 2) as u32;
        let n = unsafe { ns_play(self.p, buf.as_mut_ptr(), frames) };
        if n < frames {
            return Err(self.error());
        }
        Ok(n as usize * 2)
    }

    /// The last values written to the 32 registers of a chip.
    pub fn regs(&mut self, chip: usize) -> Option<[u8; 32]> {
        let mut r = [0u8; 32];
        (unsafe { ns_regs(self.p, chip as c_uint, r.as_mut_ptr()) } != 0).then_some(r)
    }

    /// Mute or unmute one voice (0..=2) of a chip.
    pub fn mute(&mut self, chip: usize, voice: usize, audible: bool) {
        let enable = audible == mute_flag_is_audible();
        unsafe { ns_mute(self.p, chip as c_uint, voice as c_uint, enable as c_int) };
    }

    pub fn time_ms(&self) -> u32 {
        unsafe { ns_time_ms(self.p) }
    }

    /// Run the emulation silently until its clock reaches `ms`.
    pub fn skip_to(&mut self, ms: u32) -> Result<(), String> {
        if unsafe { ns_skip_to(self.p, ms) } == 0 {
            return Err(self.error());
        }
        Ok(())
    }

    pub fn chip_base(&self, i: usize) -> u16 {
        unsafe { ns_chip_base(self.p, i as c_uint) as u16 }
    }

    /// libsidplayfp's own HVSC fingerprint of the loaded tune.
    pub fn md5(&mut self, newer: bool) -> Option<String> {
        let mut out = [0 as c_char; 40];
        if unsafe { ns_md5(self.p, newer as c_int, out.as_mut_ptr()) } == 0 {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(out.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { ns_free(self.p) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidfile::{hex, md5_new, md5_old, tests::tiny_psid};

    fn opts() -> LoadOpts {
        LoadOpts {
            rate: 44100,
            ..Default::default()
        }
    }

    #[test]
    fn plays_the_tiny_tune_and_exposes_registers() {
        let tune = tiny_psid(2, 3, false, "Tiny");
        let mut e = Engine::new().unwrap();
        assert_eq!(e.load(&tune, 2, opts()).unwrap(), 2);
        assert_eq!(e.chips, 1);
        assert_eq!(e.chip_base(0), 0xd400);
        let mut buf = vec![0i16; 44100 * 2 / 2];
        assert_eq!(e.play(&mut buf).unwrap(), buf.len());
        let loud = buf.iter().map(|s| s.unsigned_abs() as u32).max().unwrap();
        assert!(loud > 500, "silent output, peak {loud}");
        let r = e.regs(0).unwrap();
        assert_eq!(r[0x18], 0x0f);
        assert_eq!(r[0x04], 0x41);
        assert_eq!(r[0x0b], 0x11);
        assert!(r[0x01] == 0x1c || r[0x01] == 0x0e);
        assert!(e.regs(1).is_none());
        assert!((450..=550).contains(&e.time_ms()), "{}", e.time_ms());
        // Muting all three voices silences the chip. (With libsidplayfp
        // 2.x a mute takes effect at the voice's next control register
        // write, so mute right after loading.)
        e.load(&tune, 2, opts()).unwrap();
        for v in 0..3 {
            e.mute(0, v, false);
        }
        e.play(&mut buf).unwrap();
        e.play(&mut buf).unwrap();
        let tail = &buf[buf.len() / 2..];
        let swing = *tail.iter().max().unwrap() as i32 - *tail.iter().min().unwrap() as i32;
        assert!(swing < 300, "muted output swings {swing}");
        // Unmuted again (voice 1 writes its control register every
        // frame), then skip ahead without output.
        for v in 0..3 {
            e.mute(0, v, true);
        }
        let t = std::time::Instant::now();
        e.skip_to(60_000).unwrap();
        assert!(e.time_ms() >= 60_000, "{}", e.time_ms());
        assert!(t.elapsed().as_secs() < 20);
        e.play(&mut buf).unwrap();
        let swing = *buf.iter().max().unwrap() as i32 - *buf.iter().min().unwrap() as i32;
        assert!(swing > 1000, "silent after unmute and seek: {swing}");
        assert!(!library_version().is_empty());
        assert!(["reSIDfp", "SIDLite"].contains(&emulation().as_str()));
    }

    #[test]
    fn our_md5_matches_libsidplayfp() {
        for (version, songs, ntsc) in [(2, 1, false), (2, 40, true), (1, 3, false), (3, 2, true)] {
            let tune = tiny_psid(version, songs, ntsc, "Fingerprint");
            let mut e = Engine::new().unwrap();
            e.load(&tune, 0, opts()).unwrap();
            assert_eq!(e.md5(false).unwrap(), hex(&md5_old(&tune).unwrap()));
            assert_eq!(e.md5(true).unwrap(), hex(&md5_new(&tune)));
        }
    }

    #[test]
    fn rejects_bad_data() {
        let mut e = Engine::new().unwrap();
        assert!(e.load(b"not a tune at all", 1, opts()).is_err());
    }
}
