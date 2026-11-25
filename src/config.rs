//! `~/.config/nirusid/config.toml` and the XDG directories.
//!
//! Every key is optional; a missing or broken file gives the defaults (and a
//! broken one is never overwritten until the user changes a setting).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn env_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}
pub fn config_dir() -> PathBuf {
    env_dir("XDG_CONFIG_HOME", ".config").join("nirusid")
}
pub fn data_dir() -> PathBuf {
    env_dir("XDG_DATA_HOME", ".local/share").join("nirusid")
}
pub fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME", ".local/share")
}
pub fn cache_dir() -> PathBuf {
    env_dir("XDG_CACHE_HOME", ".cache").join("nirusid")
}
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("nirusid-{}", unsafe { libc::getuid() }))
        })
}

/// `~/x` and `$HOME/x` to absolute paths.
pub fn expand(p: &str) -> PathBuf {
    let p = p.trim();
    if p == "~" {
        return home();
    }
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("$HOME/")) {
        return home().join(rest);
    }
    PathBuf::from(p)
}

/// The reverse of `expand` for display and saving.
pub fn tilde(p: &Path) -> String {
    let h = home();
    match p.strip_prefix(&h) {
        Ok(rest) if h != Path::new("/") => format!("~/{}", rest.display()),
        _ => p.display().to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    One,
    All,
}

impl Repeat {
    pub fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::One => "one",
            Repeat::All => "all",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChipModel {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "6581")]
    M6581,
    #[serde(rename = "8580")]
    M8580,
}

impl ChipModel {
    pub fn next(self) -> ChipModel {
        match self {
            ChipModel::Auto => ChipModel::M6581,
            ChipModel::M6581 => ChipModel::M8580,
            ChipModel::M8580 => ChipModel::Auto,
        }
    }
    pub fn code(self) -> i32 {
        self as i32
    }
    pub fn label(self) -> &'static str {
        match self {
            ChipModel::Auto => "auto",
            ChipModel::M6581 => "6581",
            ChipModel::M8580 => "8580",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockMode {
    #[default]
    Auto,
    Pal,
    Ntsc,
}

impl ClockMode {
    pub fn next(self) -> ClockMode {
        match self {
            ClockMode::Auto => ClockMode::Pal,
            ClockMode::Pal => ClockMode::Ntsc,
            ClockMode::Ntsc => ClockMode::Auto,
        }
    }
    pub fn code(self) -> i32 {
        self as i32
    }
    pub fn label(self) -> &'static str {
        match self {
            ClockMode::Auto => "auto",
            ClockMode::Pal => "PAL",
            ClockMode::Ntsc => "NTSC",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The SID library (HVSC or any folder of .sid files).
    pub library: String,
    /// Seconds to play a subtune whose length is unknown.
    pub default_length: u32,
    /// Play every subtune of a file before moving on.
    pub play_all_subtunes: bool,
    pub repeat: Repeat,
    pub shuffle: bool,
    /// 0..=100.
    pub volume: u8,
    pub chip_model: ChipModel,
    pub clock: ClockMode,
    /// reSIDfp's resampling filter: better treble, more CPU.
    pub resample: bool,
    /// Frames per second of the animated views while playing.
    pub fps: u32,
    /// "petscii" for the pixel font in headings and the chip view, "ttf"
    /// for the theme font everywhere.
    pub font: String,
    /// "theme" (live NIRUX colours) or "c64" (the C64's blues).
    pub palette: String,
    /// Show the raster bars, chip view and piano roll.
    pub visuals: bool,
    pub export_dir: String,
    /// Audio sink: empty picks pw-cat, pacat or aplay. Otherwise a shell
    /// command that reads 16-bit stereo PCM on stdin; `%r` is the rate.
    pub audio: String,
    /// How far the pictures lag behind the emulation, for the audio buffers.
    pub av_delay_ms: u32,
    pub kernal_rom: String,
    pub basic_rom: String,
    pub chargen_rom: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            library: "~/Music/SID".into(),
            default_length: 180,
            play_all_subtunes: false,
            repeat: Repeat::Off,
            shuffle: false,
            volume: 85,
            chip_model: ChipModel::Auto,
            clock: ClockMode::Auto,
            resample: false,
            fps: 30,
            font: "petscii".into(),
            palette: "theme".into(),
            visuals: true,
            export_dir: "~/Music/NIRUSID".into(),
            audio: String::new(),
            av_delay_ms: 60,
            kernal_rom: String::new(),
            basic_rom: String::new(),
            chargen_rom: String::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        config_dir().join("config.toml")
    }

    /// The configuration and whether the file may be rewritten.
    pub fn load() -> (Config, bool) {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &Path) -> (Config, bool) {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Config>(&text) {
                Ok(c) => (c.sanitized(), true),
                Err(e) => {
                    eprintln!("nirusid: {}: {e}; using defaults", path.display());
                    (Config::default(), false)
                }
            },
            Err(_) => (Config::default(), true),
        }
    }

    fn sanitized(mut self) -> Config {
        self.volume = self.volume.min(100);
        self.fps = self.fps.clamp(10, 60);
        self.default_length = self.default_length.clamp(5, 3600);
        self.av_delay_ms = self.av_delay_ms.min(1000);
        if self.library.trim().is_empty() {
            self.library = Config::default().library;
        }
        self
    }

    pub fn library_dir(&self) -> PathBuf {
        expand(&self.library)
    }

    pub fn export_path(&self) -> PathBuf {
        expand(&self.export_dir)
    }

    pub fn petscii(&self) -> bool {
        self.font != "ttf"
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let head = "# NIRUSID settings. Changed from the program too (F2).\n";
        write_atomic(path, format!("{head}{text}").as_bytes())
    }
}

/// Write through a temporary file and a rename, so a crash never leaves a
/// half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_partial_files_and_round_trip() {
        let d = std::env::temp_dir().join(format!("nirusid-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("config.toml");
        let (c, writable) = Config::load_from(&p);
        assert!(writable);
        assert_eq!(c, Config::default());
        assert_eq!(c.library, "~/Music/SID");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            &p,
            "library = \"/srv/hvsc\"\nchip_model = \"8580\"\nclock = \"ntsc\"\nrepeat = \"all\"\nvolume = 250\nfps = 500\n",
        )
        .unwrap();
        let (c, _) = Config::load_from(&p);
        assert_eq!(c.library_dir(), PathBuf::from("/srv/hvsc"));
        assert_eq!(c.chip_model, ChipModel::M8580);
        assert_eq!(c.clock, ClockMode::Ntsc);
        assert_eq!(c.repeat, Repeat::All);
        assert_eq!(c.volume, 100);
        assert_eq!(c.fps, 60);
        assert_eq!(c.default_length, 180);
        c.save_to(&p).unwrap();
        assert_eq!(Config::load_from(&p).0, c);
        // A broken file gives defaults and must not be overwritten.
        std::fs::write(&p, "volume = [").unwrap();
        let (c, writable) = Config::load_from(&p);
        assert!(!writable);
        assert_eq!(c, Config::default());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn cycles_and_paths() {
        assert_eq!(Repeat::Off.next(), Repeat::All);
        assert_eq!(ChipModel::Auto.next().next(), ChipModel::M8580);
        assert_eq!(ClockMode::Ntsc.next(), ClockMode::Auto);
        assert_eq!(expand("/a/b"), PathBuf::from("/a/b"));
        assert!(expand("~/Music").ends_with("Music"));
    }
}
