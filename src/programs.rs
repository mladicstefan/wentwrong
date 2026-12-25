//! The only file that starts other programs.
#![expect(clippy::disallowed_types, reason = "this file is where programs are started")]

use command_fds::{CommandFdExt, FdMapping};
use std::io::{self, PipeReader, PipeWriter, pipe};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// A running Chromium. It closes when `to` is dropped.
#[derive(Debug)]
pub(crate) struct Chromium {
    pub(crate) process: Child,
    pub(crate) to: PipeWriter,
    pub(crate) from: PipeReader,
}

pub(crate) fn start_chromium(program: &Path, profile: &Path) -> io::Result<Chromium> {
    let (its_input, to) = pipe()?;
    let (from, its_output) = pipe()?;
    let mut command = Command::new(program);
    let _ = command
        .args(["--remote-debugging-pipe", "--no-first-run", "--no-default-browser-check"])
        // Otherwise Chromium keeps what is typed, also passwords, in its files for restoring a session.
        .arg("--incognito")
        // Fewer calls from Chromium to Google.
        // Going back would show a page that this program no longer knows.
        .arg("--disable-back-forward-cache")
        .args(["--disable-background-networking", "--disable-component-update", "--disable-sync"])
        .arg({
            let mut option = std::ffi::OsString::from("--user-data-dir=");
            option.push(profile);
            option
        })
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Chromium reads from 3 and writes to 4.
        .fd_mappings(vec![
            FdMapping { parent_fd: its_input.into(), child_fd: 3 },
            FdMapping { parent_fd: its_output.into(), child_fd: 4 },
        ])
        .map_err(io::Error::other)?;
    Ok(Chromium { process: command.spawn()?, to, from })
}
