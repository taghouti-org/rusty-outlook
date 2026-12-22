//! Lets a second launch bring back the window that is already running, even from the tray.

use anyhow::{Context, Result};
use std::fs::{self, File, TryLockError};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

const WAIT: Duration = Duration::from_millis(500);

/// The first running copy. Later launches connect to its loopback port.
pub struct Instance {
    _lock: File,
    listener: TcpListener,
}

impl Instance {
    /// Returns nothing when another copy already holds this folder.
    pub fn claim(dir: &Path) -> Result<Option<Self>> {
        fs::create_dir_all(dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("instance.lock"))?;
        match lock.try_lock() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        crate::session::save_json(&dir.join("instance.json"), &listener.local_addr()?.port())?;
        Ok(Some(Self {
            _lock: lock,
            listener,
        }))
    }

    /// Only opening a view is accepted, so other local programs can't do more than that.
    pub fn listen(self, open: impl Fn(&'static str) + Send + 'static) {
        std::thread::spawn(move || {
            // Move the whole value in, so the lock is held as long as the port is open.
            let instance = self;
            for stream in instance.listener.incoming() {
                let Ok(mut stream) = stream else {
                    std::thread::sleep(WAIT);
                    continue;
                };
                let mut request = [0; 1];
                if stream.set_read_timeout(Some(WAIT)).is_err()
                    || stream.read_exact(&mut request).is_err()
                {
                    continue;
                }
                let view = match &request {
                    b"s" => "show",
                    b"c" => "calendar",
                    _ => continue,
                };
                open(view);
                let _ = stream.write_all(b"k");
            }
        });
    }
}

/// Asks the running copy to show its window.
pub fn show_running(dir: &Path, calendar: bool) -> Result<()> {
    let port: u16 = serde_json::from_slice(&fs::read(dir.join("instance.json"))?)?;
    let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), WAIT)?;
    stream.set_read_timeout(Some(WAIT * 4))?;
    stream.write_all(if calendar { b"c" } else { b"s" })?;
    let mut reply = [0; 1];
    stream
        .read_exact(&mut reply)
        .context("The running window did not answer.")?;
    anyhow::ensure!(&reply == b"k", "Another program answered.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_opens_the_first_and_cannot_send_other_commands() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(show_running(dir.path(), false).is_err());
        let first = Instance::claim(dir.path())?.unwrap();
        assert!(Instance::claim(dir.path())?.is_none());
        let port = first.listener.local_addr()?.port();
        let (sender, opened) = std::sync::mpsc::channel();
        first.listen(move |view| sender.send(view).unwrap());
        assert!(
            Instance::claim(dir.path())?.is_none(),
            "the lock must outlive startup"
        );
        let mut other = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        other.write_all(b"q")?;
        assert!(other.read_exact(&mut [0; 1]).is_err());
        show_running(dir.path(), false)?;
        show_running(dir.path(), true)?;
        assert_eq!(opened.try_iter().collect::<Vec<_>>(), ["show", "calendar"]);
        Ok(())
    }
}
