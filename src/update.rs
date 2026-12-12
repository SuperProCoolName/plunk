use crate::{Result, execute, io_err, quiet_command, tools_dir};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
use tempfile::Builder;

const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const LAST_CHECK: &str = "yt-dlp-last-check";
const BASE_PACK: &str = "pack-0.1.0";

fn executable(directory: &Path) -> PathBuf {
    directory.join("yt-dlp.exe")
}

fn version(tag: &str) -> Option<[u32; 4]> {
    let parts: Vec<_> = tag.split('.').collect();
    if !(3..=4).contains(&parts.len())
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
    {
        return None;
    }
    let mut version = [0; 4];
    for (part, number) in parts.iter().zip(&mut version) {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    Some(version)
}

pub(crate) fn managed_executable(directory: &Path) -> Option<PathBuf> {
    let latest = fs::read_dir(directory)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let tag = name.to_str()?.strip_prefix("yt-dlp-")?;
            let version = version(tag)?;
            let folder = entry.path();
            (folder.join("complete").is_file() && executable(&folder).is_file())
                .then(|| (version, executable(&folder)))
        })
        .max_by_key(|(version, _)| *version);
    latest.map(|(_, current)| current).or_else(|| {
        let pack = directory.join(BASE_PACK);
        let binary = executable(&pack);
        (pack.join("complete").is_file() && binary.is_file()).then_some(binary)
    })
}

fn check_due(directory: &Path) -> bool {
    fs::metadata(directory.join(LAST_CHECK))
        .and_then(|file| file.modified())
        .ok()
        .and_then(|time| SystemTime::now().duration_since(time).ok())
        .is_none_or(|elapsed| elapsed >= WEEK)
}

pub fn ytdlp_check_due() -> bool {
    cfg!(all(windows, target_arch = "x86_64"))
        && tools_dir().is_some_and(|directory| {
            managed_executable(&directory).is_some() && check_due(&directory)
        })
}

/// Updates the Plunk-managed copy. An automatic check may be skipped.
pub fn update_ytdlp(manual: bool, cancel: &AtomicBool) -> Result<Option<String>> {
    let Some(directory) = tools_dir().filter(|_| cfg!(all(windows, target_arch = "x86_64"))) else {
        return if manual {
            Err("This command updates the Windows x64 copy installed by Plunk. Update your yt-dlp installation separately.".into())
        } else {
            Ok(None)
        };
    };
    if managed_executable(&directory).is_none() {
        return if manual {
            Err("Run Setup tools.cmd next to Plunk to install its own copy of yt-dlp. Update other installations separately.".into())
        } else {
            Ok(None)
        };
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("yt-dlp-update.lock"))
        .map_err(io_err)?;
    match fs2::FileExt::try_lock_exclusive(&lock) {
        Ok(()) => {}
        Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
            return if manual {
                Err("Another Plunk window is already updating yt-dlp.".into())
            } else {
                Ok(None)
            };
        }
        Err(error) => return Err(io_err(error)),
    }
    if !manual && !check_due(&directory) {
        return Ok(None);
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled.".into());
    }
    let current = managed_executable(&directory).ok_or("Run Setup tools.cmd to install yt-dlp.")?;
    let stage = Builder::new()
        .prefix(".yt-dlp-update-")
        .tempdir_in(&directory)
        .map_err(io_err)?;
    let script = stage.path().join("update-ytdlp.ps1");
    fs::write(&script, include_str!("update-ytdlp.ps1")).map_err(io_err)?;
    let system = PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
    let powershell = system.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = quiet_command(powershell.as_os_str());
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .arg("-ToolsDirectory")
        .arg(&directory)
        .arg("-Current")
        .arg(current);
    let mut message = None;
    let result = execute(&mut command, cancel, |line| {
        if let Some(text) = line.strip_prefix("PLUNK_UPDATE ") {
            message = Some(text.to_owned());
        }
    });
    // Throttle failed background requests too. The manual button always retries.
    if !cancel.load(Ordering::Acquire) {
        let _ = write_stamp(&directory);
    }
    result?;
    message
        .map(Some)
        .ok_or_else(|| "Could not read the yt-dlp update result.".into())
}

fn write_stamp(directory: &Path) -> io::Result<()> {
    let mut stamp = tempfile::NamedTempFile::new_in(directory)?;
    stamp.write_all(b"checked\n")?;
    stamp.persist(directory.join(LAST_CHECK))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_install_cannot_displace_working_copy() {
        let tools = tempfile::tempdir().unwrap();
        let make = |name: &str, complete| {
            let dir = tools.path().join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(executable(&dir), []).unwrap();
            if complete {
                fs::write(dir.join("complete"), []).unwrap();
            }
            executable(&dir)
        };
        let original = make(BASE_PACK, true);
        assert_eq!(managed_executable(tools.path()), Some(original));
        make("yt-dlp-2026.12.06", true);
        let newer = make("yt-dlp-2026.12.06.2", true);
        make("yt-dlp-2026.12.06.10", false);
        make("yt-dlp-latest", true);
        assert_eq!(managed_executable(tools.path()), Some(newer));
        assert!(check_due(tools.path()));
        write_stamp(tools.path()).unwrap();
        assert!(!check_due(tools.path()));
    }
}
