//! NIRUSID: a SID music player for the NIRUX desktop.
mod app;
mod draw;
mod gui;
mod keymap;

use nirusid::config::Config;
use std::path::PathBuf;

const HELP: &str = "NIRUSID, a SID music player for NIRUX

Usage:
  nirusid [FILE.sid ...]      open the window (and play the files)
  nirusid --new-window FILE   do not hand the files to a running NIRUSID
  nirusid --info FILE.sid     header, HVSC length and STIL entry as text
  nirusid --scan              build the library index and print its size
  nirusid --version

Settings: ~/.config/nirusid/config.toml (F2 in the window).
Press ? in the window for every key.";

fn main() {
    nirukit::app::init("nirusid");
    let started = std::time::Instant::now();
    // libsidplayfp builds its filter tables with OpenMP. Its idle worker
    // threads would otherwise spin after that; let them sleep instead.
    if std::env::var_os("OMP_WAIT_POLICY").is_none() {
        std::env::set_var("OMP_WAIT_POLICY", "PASSIVE");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut files = Vec::new();
    let mut new_window = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--version" | "-V" => {
                println!("NIRUSID {}", env!("CARGO_PKG_VERSION"));
                println!(
                    "libsidplayfp {} with {}",
                    nirusid::engine::library_version(),
                    nirusid::engine::emulation()
                );
                return;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return;
            }
            "--new-window" => new_window = true,
            "--info" => {
                let Some(f) = it.next() else {
                    eprintln!("nirusid: --info needs a file");
                    std::process::exit(2);
                };
                let (cfg, _) = Config::load();
                match app::info_text(std::path::Path::new(f), &cfg) {
                    Ok(t) => print!("{t}"),
                    Err(e) => {
                        eprintln!("nirusid: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            "--scan" => {
                let (cfg, _) = Config::load();
                let root = cfg.library_dir();
                let sl = nirusid::index::songlengths_file(&root)
                    .and_then(|p| std::fs::read(p).ok())
                    .map(|b| {
                        nirusid::songlengths::Songlengths::parse(&String::from_utf8_lossy(&b))
                    });
                let stamp =
                    nirusid::index::stamp_of(nirusid::index::songlengths_file(&root).as_deref());
                let t = std::time::Instant::now();
                let lib = nirusid::index::Library::scan(&root, None, sl.as_ref(), &|_| {});
                if let Err(e) = lib.save_cache(stamp) {
                    eprintln!("nirusid: could not write the index cache: {e}");
                }
                println!(
                    "{} tunes in {} folders below {} ({:.0} ms)",
                    lib.len(),
                    lib.dirs.len(),
                    root.display(),
                    t.elapsed().as_secs_f64() * 1000.0
                );
                return;
            }
            s if s.starts_with("--") => {
                eprintln!("nirusid: unknown option {s} (try --help)");
                std::process::exit(2);
            }
            f => {
                let p = PathBuf::from(f);
                let p = if p.is_absolute() {
                    p
                } else {
                    std::env::current_dir().unwrap_or_default().join(p)
                };
                files.push(p);
            }
        }
    }
    if !new_window {
        let lines: Vec<String> = if files.is_empty() {
            vec!["raise".into()]
        } else {
            files
                .iter()
                .map(|f| format!("open\t{}", f.display()))
                .collect()
        };
        if nirusid::instance::hand_over(&lines) {
            return;
        }
    }
    let (cfg, writable) = Config::load();
    let waker = gui::shell::waker();
    let mut app = app::SidApp::new(cfg, writable, waker, files);
    let opts = gui::shell::Opts {
        title: "NIRUSID",
        class: "nirusid",
        size: (1120, 760),
        pos: (0, 0),
        min: (640, 480),
        kind: gui::x::Kind::Normal,
        icon: gui::icons,
        watch: Vec::new(),
        claim: None,
        conn: None,
    };
    if let Err(e) = gui::shell::run(&mut app, opts, started) {
        eprintln!("nirusid: display/window initialization failed: {e}");
        std::process::exit(1);
    }
}
