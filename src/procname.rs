//! Name des Programms, das gerade im Vordergrund eines Terminals läuft (zsh, nvim, htop …).
//!
//! Wie iTerm2 (`PTYTask.foregroundProcessGroup`): `tcgetpgrp()` auf den PTY-Master liefert die
//! Vordergrund-Prozessgruppe. Ihren Namen gibt unter Linux `/proc/<pid>/comm`, unter macOS
//! `proc_name()` (libproc). Beide C-Funktionen stecken in der Systembibliothek, die Rust ohnehin
//! linkt – deshalb ohne libc-Crate.

use std::os::fd::RawFd;
use std::path::PathBuf;

extern "C" {
    fn tcgetpgrp(fd: i32) -> i32;
}

/// Vordergrund-Prozessgruppe des Terminals am PTY-Master `fd`.
pub fn foreground_pgid(fd: RawFd) -> Option<i32> {
    // SAFETY: tcgetpgrp liest nur; ein ungültiger fd liefert -1.
    let pgid = unsafe { tcgetpgrp(fd) };
    (pgid > 0).then_some(pgid)
}

/// Kurzname eines Prozesses.
#[cfg(target_os = "linux")]
pub fn process_name(pid: i32) -> Option<String> {
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Kurzname eines Prozesses.
#[cfg(target_os = "macos")]
pub fn process_name(pid: i32) -> Option<String> {
    extern "C" {
        fn proc_name(pid: i32, buffer: *mut std::ffi::c_void, buffersize: u32) -> i32;
    }
    let mut buf = [0u8; 256];
    // SAFETY: proc_name schreibt höchstens `buffersize` Bytes in buf und gibt die Länge zurück.
    let len = unsafe { proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 {
        return None;
    }
    let name = String::from_utf8_lossy(&buf[..len as usize])
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

/// Andere Systeme: kein Prozessname, der Tab zeigt dann den OSC-Titel.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn process_name(_pid: i32) -> Option<String> {
    None
}

/// Vordergrund-Programm des Terminals; sonst der Name der Shell selbst.
pub fn foreground_name(master_fd: RawFd, shell_pid: u32) -> Option<String> {
    foreground_pgid(master_fd)
        .and_then(process_name)
        .or_else(|| process_name(shell_pid as i32))
}

/// Arbeitsverzeichnis eines Prozesses (für relative Pfade in Links).
#[cfg(target_os = "linux")]
pub fn process_cwd(pid: i32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// Arbeitsverzeichnis eines Prozesses (für relative Pfade in Links).
/// `proc_pidinfo(PROC_PIDVNODEPATHINFO)` füllt `struct proc_vnodepathinfo`: zweimal
/// `vnode_info` (152 Bytes) + Pfad (1024 Bytes); zuerst kommt das Arbeitsverzeichnis.
#[cfg(target_os = "macos")]
pub fn process_cwd(pid: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn proc_pidinfo(
            pid: i32,
            flavor: i32,
            arg: u64,
            buffer: *mut std::ffi::c_void,
            buffersize: i32,
        ) -> i32;
    }
    const PROC_PIDVNODEPATHINFO: i32 = 9;
    const VNODE_INFO_SIZE: usize = 152;
    const MAXPATHLEN: usize = 1024;
    const SIZE: usize = 2 * (VNODE_INFO_SIZE + MAXPATHLEN);
    let mut buf = [0u64; SIZE / 8];
    // SAFETY: proc_pidinfo schreibt höchstens `buffersize` Bytes in buf.
    let n = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDVNODEPATHINFO,
            0,
            buf.as_mut_ptr().cast(),
            SIZE as i32,
        )
    };
    if n as usize != SIZE {
        return None;
    }
    // SAFETY: buf ist SIZE Bytes groß und vollständig initialisiert.
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), SIZE) };
    let path = &bytes[VNODE_INFO_SIZE..VNODE_INFO_SIZE + MAXPATHLEN];
    let len = path.iter().position(|&b| b == 0)?;
    (len > 0).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&path[..len])))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn process_cwd(_pid: i32) -> Option<PathBuf> {
    None
}

/// Arbeitsverzeichnis des Vordergrund-Programms, sonst das der Shell.
pub fn foreground_cwd(master_fd: RawFd, shell_pid: u32) -> Option<PathBuf> {
    foreground_pgid(master_fd)
        .and_then(process_cwd)
        .or_else(|| process_cwd(shell_pid as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsRawFd;

    #[test]
    fn own_process_has_a_name() {
        let me = std::process::id() as i32;
        assert!(process_name(me).is_some_and(|n| !n.is_empty()));
        assert_eq!(process_name(i32::MAX), None);
    }

    #[test]
    fn own_cwd() {
        let me = std::process::id() as i32;
        assert_eq!(process_cwd(me), std::env::current_dir().ok());
    }

    #[test]
    fn no_terminal_falls_back_to_shell() {
        // /dev/null ist kein Terminal → keine Vordergrund-Gruppe → Name des „Shell“-Prozesses
        let devnull = std::fs::File::open("/dev/null").unwrap();
        assert_eq!(foreground_pgid(devnull.as_raw_fd()), None);
        let me = std::process::id();
        assert_eq!(
            foreground_name(devnull.as_raw_fd(), me),
            process_name(me as i32)
        );
        assert_eq!(foreground_pgid(-1), None);
    }
}
