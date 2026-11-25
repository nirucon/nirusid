//! One window per user: `nirusid FILE.sid` hands the file to the running
//! NIRUSID over a Unix socket in `$XDG_RUNTIME_DIR` and exits. The listener
//! is a thread blocked in `accept()`: no polling.
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub fn socket_path() -> PathBuf {
    let dir = crate::config::runtime_dir();
    if !dir.is_dir() {
        use std::os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    }
    dir.join("nirusid.sock")
}

/// Send lines to a running instance; true when it answered.
pub fn hand_over(lines: &[String]) -> bool {
    let Ok(mut s) = UnixStream::connect(socket_path()) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let mut msg = lines.join("\n");
    msg.push_str("\n.\n");
    if s.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(s).read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

pub struct Listener {
    path: PathBuf,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Listen for other invocations; every message (its lines) goes to
/// `deliver`. None when another instance is already listening.
pub fn listen(deliver: Box<dyn Fn(Vec<String>) + Send>) -> Option<Listener> {
    let path = socket_path();
    if UnixStream::connect(&path).is_ok() {
        return None;
    }
    let _ = std::fs::remove_file(&path);
    let l = UnixListener::bind(&path).ok()?;
    std::thread::Builder::new()
        .name("nirusid-instance".into())
        .spawn(move || {
            for conn in l.incoming() {
                let Ok(conn) = conn else { continue };
                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                let mut lines = Vec::new();
                let mut r = BufReader::new(&conn);
                let mut line = String::new();
                while r.read_line(&mut line).unwrap_or(0) > 0 {
                    let t = line.trim_end_matches('\n').to_string();
                    line.clear();
                    if t == "." {
                        break;
                    }
                    lines.push(t);
                }
                deliver(lines);
                let _ = (&conn).write_all(b"ok\n");
            }
        })
        .ok()?;
    Some(Listener { path })
}
