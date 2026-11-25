//! NIRUSID library: SID files, the HVSC databases, the library index, the
//! engine, the player thread, MPRIS and the small helpers around them. The
//! window lives in the binary (`src/main.rs`, `src/app.rs`, `src/gui`).
pub mod config;
pub mod engine;
pub mod export;
pub mod index;
pub mod instance;
pub mod lists;
pub mod mpris;
pub mod nirux_music;
pub mod player;
pub mod sidfile;
pub mod sink;
pub mod songlengths;
pub mod stil;
pub mod voices;
