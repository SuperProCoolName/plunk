use crate::release::{Binaries, CLI, GUI};
use native_windows_gui as nwg;
use std::{
    env,
    ffi::OsStr,
    fs::{self, OpenOptions},
    io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::{Component, Path, PathBuf},
    process::{self, Command},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0},
    System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

const PREFIX: &str = ".plunk-update-";
const HELPER: &str = "updater.exe";
const READY: &str = "ready";
const APPLY: &str = "--apply-plunk-update";
const RESTART: &str = "--plunk-update-restart";

pub fn start(binaries: Binaries) -> io::Result<()> {
    let exe = env::current_exe()?;
    let directory = exe.parent().ok_or_else(invalid_path)?;
    let stage = tempfile::Builder::new()
        .prefix(PREFIX)
        .tempdir_in(directory)?;
    fs::write(stage.path().join(GUI), binaries.gui)?;
    fs::write(stage.path().join(CLI), binaries.cli)?;
    let helper = stage.path().join(HELPER);
    fs::copy(&exe, &helper)?;
    Command::new(helper)
        .arg(APPLY)
        .arg(process::id().to_string())
        .arg(exe.file_name().ok_or_else(invalid_path)?)
        .spawn()?;
    let _ = stage.keep();
    Ok(())
}

fn invalid_path() -> io::Error {
    io::Error::other("Invalid Plunk update path.")
}

fn filename(name: &OsStr) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(part)) if part == name) && parts.next().is_none()
}

fn stage_name(name: &OsStr) -> bool {
    filename(name) && name.to_str().is_some_and(|s| s.starts_with(PREFIX))
}

fn wait_for_exit(pid: u32, timeout: u32) -> io::Result<()> {
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(())
        } else {
            Err(error)
        };
    }
    let _handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    if unsafe { WaitForSingleObject(handle, timeout) } != WAIT_OBJECT_0 {
        return Err(io::Error::other("Plunk did not close in time."));
    }
    Ok(())
}

fn pid(value: &OsStr) -> io::Result<u32> {
    value
        .to_str()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&value| value != 0 && value != process::id())
        .ok_or_else(|| io::Error::other("Invalid Plunk process ID."))
}

pub fn run() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [mode, parent, target] if mode == APPLY => {
            if let Err(error) = apply(parent, target) {
                nwg::simple_message("Plunk update", &error.to_string());
            }
        }
        [mode, folder, helper] if mode == RESTART => match restart_details(folder, helper) {
            Ok(restart) => crate::window::run(Some(restart)),
            Err(error) => {
                nwg::simple_message("Plunk update", &error.to_string());
            }
        },
        _ => crate::window::run(None),
    }
}

fn apply(parent: &OsStr, name: &OsStr) -> io::Result<()> {
    let exe = env::current_exe()?;
    let stage = exe.parent().ok_or_else(invalid_path)?;
    let folder = stage
        .file_name()
        .filter(|name| stage_name(name))
        .ok_or_else(invalid_path)?;
    if exe.file_name() != Some(OsStr::new(HELPER))
        || !filename(name)
        || name.eq_ignore_ascii_case(CLI)
    {
        return Err(invalid_path());
    }
    let directory = stage.parent().ok_or_else(invalid_path)?;
    let target = directory.join(name);
    wait_for_exit(pid(parent)?, 30_000)?;

    let restart = || {
        Command::new(&target)
            .arg(RESTART)
            .arg(folder)
            .arg(process::id().to_string())
            .spawn()
    };
    if let Err(error) = install(stage, &exe, &target, &restart) {
        let (error, can_restart) = error;
        if can_restart && restart().is_ok() {
            return Err(io::Error::other(format!(
                "Could not install the update. Plunk reopened with the previous installation.\n\n{error}"
            )));
        }
        return Err(io::Error::other(format!(
            "Could not install the update. Update files are in {}.\n\n{error}",
            stage.display()
        )));
    }
    Ok(())
}

type InstallResult = Result<(), (io::Error, bool)>;

fn install(
    stage: &Path,
    helper: &Path,
    target: &Path,
    restart: impl Fn() -> io::Result<process::Child>,
) -> InstallResult {
    let directory = target.parent().ok_or_else(|| (invalid_path(), false))?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join(".plunk-update.lock"))
        .map_err(|error| (error, true))?;
    fs2::FileExt::try_lock_exclusive(&lock).map_err(|error| (error, true))?;
    if fs::read(target).map_err(|error| (error, true))?
        != fs::read(helper).map_err(|error| (error, true))?
    {
        return Err((
            io::Error::other("The installed Plunk changed during the update."),
            true,
        ));
    }
    let old_gui = stage.join("previous-plunk.exe");
    let old_cli = stage.join("previous-cli.exe");
    let cli = directory.join(CLI);
    fs::copy(target, &old_gui).map_err(|error| (error, true))?;
    let had_cli = match fs::copy(&cli, &old_cli) {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err((error, true)),
    };
    fs::rename(stage.join(CLI), &cli).map_err(|error| (error, true))?;
    let restore_cli = || {
        if had_cli {
            fs::rename(&old_cli, &cli)
        } else {
            fs::remove_file(&cli)
        }
    };
    if let Err(error) = fs::rename(stage.join(GUI), target) {
        return Err(rollback(error, restore_cli()));
    }
    let started = restart().and_then(|mut child| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if child.try_wait()?.is_some() {
                return Err(io::Error::other(
                    "The new Plunk closed before its window was ready.",
                ));
            }
            if stage.join(READY).is_file() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        child.kill()?;
        child.wait()?;
        Err(io::Error::other(
            "The new Plunk window did not open in time.",
        ))
    });
    if let Err(error) = started {
        let gui = fs::rename(&old_gui, target);
        let cli = restore_cli();
        return Err(rollback(error, gui.and(cli)));
    }
    Ok(())
}

fn rollback(error: io::Error, restored: io::Result<()>) -> (io::Error, bool) {
    match restored {
        Ok(()) => (error, true),
        Err(restore_error) => (
            io::Error::other(format!(
                "{error}\nRestoring the previous installation failed: {restore_error}"
            )),
            false,
        ),
    }
}

pub struct Restart {
    stage: PathBuf,
    helper: u32,
}

fn restart_details(name: &OsStr, helper: &OsStr) -> io::Result<Restart> {
    if !stage_name(name) {
        return Err(invalid_path());
    }
    let exe = env::current_exe()?;
    let root = exe.parent().ok_or_else(invalid_path)?;
    let stage = root.join(name);
    if stage.canonicalize()?.parent() != Some(root.canonicalize()?.as_path())
        || !stage.join(HELPER).is_file()
    {
        return Err(invalid_path());
    }
    Ok(Restart {
        stage,
        helper: pid(helper)?,
    })
}

impl Restart {
    pub fn window_ready(self) {
        if fs::write(self.stage.join(READY), []).is_ok() {
            thread::spawn(move || {
                if wait_for_exit(self.helper, INFINITE).is_ok() {
                    let _ = fs::remove_dir_all(self.stage);
                }
            });
        }
    }
}
