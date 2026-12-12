use serde_json::Value;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tempfile::{Builder, TempPath};

mod settings;
pub use settings::{Settings, Theme};
mod formats;
pub use formats::FormatChoice;
mod history;
pub use history::{recent_links, remember_link, video_link};
mod browser;
pub use browser::{AUTOMATIC_BROWSER, BROWSERS};
mod update;
pub use update::{update_ytdlp, ytdlp_check_due};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clip {
    pub start: u64,
    pub end: u64,
}

fn time(text: &str) -> Option<u64> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0u64;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = part.parse().ok()?;
        if i > 0 && (part.len() != 2 || n >= 60) {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(n)?;
    }
    Some(total)
}

pub fn clip(start: &str, end: &str) -> Result<Option<Clip>> {
    if start.trim().is_empty() && end.trim().is_empty() {
        return Ok(None);
    }
    let bad = "Enter both times in seconds, M:SS or H:MM:SS.";
    let start = time(start).ok_or(bad)?;
    let end = time(end).ok_or(bad)?;
    if end <= start {
        return Err("End time must be after start time.".into());
    }
    Ok(Some(Clip { start, end }))
}

pub const QUALITIES: &[&str] = &["Best available", "Up to 1080p", "Up to 720p", "Audio (MP3)"];
pub struct Request {
    pub url: String,
    pub folder: PathBuf,
    pub quality: usize,
    pub browser: usize,
    pub clip: Option<Clip>,
}

pub fn default_folder() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| {
            u.download_dir()
                .map(Path::to_owned)
                .unwrap_or_else(|| u.home_dir().join("Downloads"))
        })
        .unwrap_or_else(|| PathBuf::from("Downloads"))
}
fn tools_dir() -> Option<PathBuf> {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("tools")))
}

fn tool(name: &str) -> Option<PathBuf> {
    let filename = format!("{name}{}", env::consts::EXE_SUFFIX);
    let tools_dir = tools_dir();
    if cfg!(all(windows, target_arch = "x86_64"))
        && name == "yt-dlp"
        && let Some(managed) = tools_dir.as_deref().and_then(update::managed_executable)
    {
        return Some(managed);
    }
    let bundled = tools_dir
        .into_iter()
        .flat_map(|d| [d.join("pack-0.1.0").join(&filename), d.join(&filename)]);
    bundled
        .chain(
            env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .filter(|p| p.is_absolute())
                .map(|p| p.join(&filename)),
        )
        .find(|p| p.is_file())
}

fn io_err(e: std::io::Error) -> String {
    e.to_string()
}

fn quiet_command(path: &OsStr) -> Command {
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

fn execute(cmd: &mut Command, cancel: &AtomicBool, mut line: impl FnMut(&str)) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled.".into());
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(io_err)?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::scope(|s| {
        let txout = tx.clone();
        s.spawn(move || {
            for row in BufReader::new(stdout).lines().map_while(|r| r.ok()) {
                if txout.send((true, row)).is_err() {
                    break;
                }
            }
        });
        s.spawn(move || {
            for row in BufReader::new(stderr).lines().map_while(|r| r.ok()) {
                if tx.send((false, row)).is_err() {
                    break;
                }
            }
        });
        let mut last_error = String::new();
        let mut stopped = false;
        loop {
            if cancel.load(Ordering::Acquire) && !stopped {
                stopped = true;
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                #[cfg(windows)]
                {
                    let taskkill = PathBuf::from(
                        env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
                    )
                    .join("System32/taskkill.exe");
                    let _ = quiet_command(taskkill.as_os_str())
                        .args(["/T", "/F", "/PID", &child.id().to_string()])
                        .output();
                }
                let _ = child.kill();
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((true, row)) => line(&row),
                Ok((false, row)) if !row.trim().is_empty() => last_error = row,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        let status = child.wait().map_err(io_err)?;
        if stopped || cancel.load(Ordering::Acquire) {
            return Err("Cancelled.".into());
        }
        if !status.success() {
            return Err(if last_error.is_empty() {
                format!(
                    "{} exited with {status}.",
                    cmd.get_program().to_string_lossy()
                )
            } else {
                last_error
            });
        }
        Ok(())
    })
}

fn estimated_bytes(meta: &Value, clip: Option<Clip>, audio: bool) -> Option<u64> {
    let duration = formats::duration(meta);
    let all = meta["requested_formats"]
        .as_array()
        .filter(|a| !a.is_empty())
        .and_then(|a| {
            a.iter()
                .map(|stream| formats::stream_bytes(stream, duration))
                .sum::<Option<f64>>()
        })
        .or_else(|| formats::stream_bytes(meta, duration));
    formats::peak_bytes(
        formats::scaled_bytes(all, duration, clip),
        duration,
        clip,
        meta["requested_formats"].is_array(),
        audio,
    )
}

fn check_space(need: Option<u64>, free: u64) -> Result<()> {
    if free == 0 {
        return Err("The destination disk is full. Choose another folder.".into());
    }
    if let Some(need) = need.filter(|need| *need > free) {
        return Err(format!(
            "About {} MiB needed, {} MiB free. Choose another folder or lower quality.",
            need.div_ceil(1048576),
            free / 1048576
        ));
    }
    Ok(())
}

fn selector(q: usize, can_convert: bool) -> Result<&'static str> {
    match (q, can_convert) {
        (0, true) => Ok("bv*+ba/b"),
        (1, true) => Ok("bv*[height<=1080]+ba/b[height<=?1080]"),
        (2, true) => Ok("bv*[height<=720]+ba/b[height<=?720]"),
        (3, true) => Ok("ba/b"),
        (0, false) => Ok("b/bv/ba"),
        (1, false) => Ok("b[height<=?1080]/bv[height<=?1080]"),
        (2, false) => Ok("b[height<=?720]/bv[height<=?720]"),
        (3, false) => Err(FFMPEG_REQUIRED.into()),
        _ => Err("Choose one of the listed qualities.".into()),
    }
}

const FFMPEG_REQUIRED: &str =
    "This option needs FFmpeg. Run Setup tools.cmd next to Plunk, then retry.";

struct Tools {
    yt: PathBuf,
    ffmpeg: Option<PathBuf>,
    args: Vec<OsString>,
    browser: usize,
}

impl Tools {
    fn new() -> Result<Self> {
        let yt = tool("yt-dlp")
            .ok_or("yt-dlp is missing. Run Setup tools.cmd next to Plunk, then retry.")?;
        let ffmpeg = tool("ffmpeg");
        let mut args: Vec<OsString> = [
            "--ignore-config",
            "--no-playlist",
            "--no-warnings",
            "--encoding",
            "utf-8",
        ]
        .map(Into::into)
        .to_vec();
        if let Some(ffmpeg) = &ffmpeg {
            args.extend(["--ffmpeg-location".into(), ffmpeg.as_os_str().into()]);
        }
        if let Some(deno) = tool("deno") {
            let mut arg = OsString::from("deno:");
            arg.push(deno);
            args.extend(["--js-runtimes".into(), arg]);
        }
        Ok(Self {
            yt,
            ffmpeg,
            args,
            browser: 0,
        })
    }

    fn command(&self) -> Command {
        let mut command = quiet_command(self.yt.as_os_str());
        command.args(&self.args);
        if self.browser != 0 {
            command.args([
                "--cookies-from-browser",
                &BROWSERS[self.browser].to_ascii_lowercase(),
            ]);
        }
        command
    }
}

fn video_info(url: &url::Url, tools: &Tools, selector: &str, cancel: &AtomicBool) -> Result<Value> {
    let mut probe = tools.command();
    probe.args(["-f", selector, "--dump-single-json", "--", url.as_str()]);
    let mut raw = String::new();
    execute(&mut probe, cancel, |s| raw.push_str(s))?;
    let meta: Value =
        serde_json::from_str(&raw).map_err(|_| "Could not read the video information.")?;
    if meta["_type"] == "playlist" || meta["_type"] == "multi_video" {
        return Err("Paste a link to one video.".into());
    }
    Ok(meta)
}

pub struct InspectError {
    pub message: String,
    pub retry_browser: Option<usize>,
}

impl From<String> for InspectError {
    fn from(message: String) -> Self {
        Self {
            message,
            retry_browser: None,
        }
    }
}

fn inspect_with(
    req: &Request,
    mut tools: Tools,
    selector: &str,
    cancel: &AtomicBool,
) -> std::result::Result<Video, InspectError> {
    let url = url::Url::parse(req.url.trim()).map_err(|_| "Paste a full video URL.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("Paste an HTTP or HTTPS video URL.".to_string().into());
    }
    if req.browser >= BROWSERS.len() {
        return Err("Unknown browser.".to_string().into());
    }
    let automatic = req.browser == AUTOMATIC_BROWSER;
    let detected = if automatic {
        browser::detected(None)
    } else {
        None
    };
    tools.browser = if automatic {
        detected.filter(|_| !browser::youtube(&url)).unwrap_or(0)
    } else {
        req.browser
    };
    let attempted_browser = (tools.browser != 0).then_some(tools.browser);
    let mut result = video_info(&url, &tools, selector, cancel);
    if automatic
        && tools.browser != 0
        && result
            .as_ref()
            .is_err_and(|error| browser::retry_signed_out(error))
        && !cancel.load(Ordering::Acquire)
    {
        tools.browser = 0;
        result = video_info(&url, &tools, selector, cancel);
    }
    match result {
        Ok(meta) => Ok(Video { meta, tools }),
        Err(message) => {
            let retry_browser = if tools.browser == 0
                && browser::needs_sign_in(&message)
                && !cancel.load(Ordering::Acquire)
            {
                browser::detected(attempted_browser)
            } else {
                None
            };
            Err(InspectError {
                message,
                retry_browser,
            })
        }
    }
}

fn validate_clip(meta: &Value, clip: Option<Clip>, can_convert: bool) -> Result<()> {
    if let Some(c) = clip {
        if c.end <= c.start {
            return Err("End time must be after start time.".into());
        }
        if !can_convert {
            return Err(FFMPEG_REQUIRED.into());
        }
        if meta["is_live"] == true {
            return Err("Clipping requires a finished recording.".into());
        }
        if meta["duration"]
            .as_f64()
            .is_some_and(|d| d > 0. && c.end as f64 > d)
        {
            return Err("End time exceeds the video duration.".into());
        }
    }
    Ok(())
}

pub struct Video {
    meta: Value,
    tools: Tools,
}

impl Video {
    pub fn title(&self) -> Option<&str> {
        self.meta["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
    }

    pub fn duration(&self) -> Option<u64> {
        formats::duration(&self.meta).map(|seconds| seconds.round() as u64)
    }

    pub fn browser(&self) -> Option<&'static str> {
        (self.tools.browser != 0).then(|| BROWSERS[self.tools.browser])
    }

    pub fn sign_in_browser(&self, error: &str) -> Option<usize> {
        (self.tools.browser == 0 && browser::needs_sign_in(error))
            .then(|| browser::detected(None))
            .flatten()
    }

    pub fn formats(&self, clip: Option<Clip>) -> Result<Vec<FormatChoice>> {
        let can_convert = self.tools.ffmpeg.is_some();
        validate_clip(&self.meta, clip, can_convert)?;
        let choices = formats::choices(&self.meta, clip, can_convert);
        if choices.is_empty() {
            return Err("No downloadable video or audio formats were found.".into());
        }
        Ok(choices)
    }

    pub fn can_convert(&self) -> bool {
        self.tools.ffmpeg.is_some()
    }

    pub fn download(
        &self,
        req: &Request,
        format: &FormatChoice,
        cancel: &AtomicBool,
        report: impl FnMut(&str),
    ) -> Result<PathBuf> {
        validate_clip(&self.meta, req.clip, self.can_convert())?;
        save_video(req, self, format, cancel, report)
    }
}

pub fn inspect(req: &Request, cancel: &AtomicBool) -> std::result::Result<Video, InspectError> {
    inspect_with(req, Tools::new()?, "b/bv/ba", cancel)
}

pub fn download(
    req: &Request,
    cancel: &AtomicBool,
    mut report: impl FnMut(&str),
) -> Result<PathBuf> {
    let tools = Tools::new()?;
    let can_convert = tools.ffmpeg.is_some();
    let selector = selector(req.quality, can_convert)?;
    if req.clip.is_some() && !can_convert {
        return Err(FFMPEG_REQUIRED.into());
    }
    report("Reading video information…");
    let video = inspect_with(req, tools, selector, cancel).map_err(|error| {
        if let Some(browser) = error.retry_browser {
            format!(
                "{}\nRetry with --cookies {}.",
                error.message,
                BROWSERS[browser].to_ascii_lowercase()
            )
        } else {
            error.message
        }
    })?;
    let meta = &video.meta;
    let format = FormatChoice {
        label: String::new(),
        height: None,
        selector: selector.into(),
        audio_only: req.quality == 3 || meta["vcodec"] == "none",
        merge: can_convert && req.quality != 3,
        mp3: req.quality == 3,
        disk_bytes: estimated_bytes(meta, req.clip, req.quality == 3),
    };
    video.download(req, &format, cancel, report)
}

fn save_video(
    req: &Request,
    video: &Video,
    format: &FormatChoice,
    cancel: &AtomicBool,
    mut report: impl FnMut(&str),
) -> Result<PathBuf> {
    if req.folder.as_os_str().is_empty() {
        return Err("Choose a destination folder.".into());
    }
    fs::create_dir_all(&req.folder).map_err(io_err)?;
    let folder = std::path::absolute(&req.folder).map_err(io_err)?;
    if let Ok(free) = fs2::available_space(&folder) {
        check_space(format.disk_bytes, free)?;
    }
    let stage = Builder::new()
        .prefix(".plunk-")
        .tempdir_in(&folder)
        .map_err(io_err)?;
    let cached = stage.path().join("source.info.json");
    serde_json::to_writer(fs::File::create(&cached).map_err(io_err)?, &video.meta)
        .map_err(|error| error.to_string())?;
    let kind = if format.audio_only { "audio" } else { "video" };
    let suffix = req
        .clip
        .map(|c| format!(" [{}s-{}s]", c.start, c.end))
        .unwrap_or_default();
    let template = format!("%(title).70s [%(id).32s]{suffix} [%(format_id).40s-{kind}].%(ext)s");
    let mut cmd = video.tools.command();
    cmd.current_dir(stage.path())
        .args(["-f", &format.selector])
        .arg("--load-info-json")
        .arg(&cached)
        .args([
            "--windows-filenames",
            "--concurrent-fragments",
            "4",
            "--no-simulate",
            "--newline",
            "--progress",
            "--progress-delta",
            "0.5",
            "--progress-template",
            "download:PLUNK_PROGRESS %(progress._percent_str)s",
            "--print",
            "after_move:PLUNK_FILE %(filepath)s",
            "-o",
            &template,
        ]);
    if format.mp3 {
        cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
    } else if format.merge {
        cmd.args(["--merge-output-format", "mp4"]);
    } else if !video.can_convert() {
        cmd.args(["--fixup", "never"]);
    }
    if let Some(c) = req.clip {
        cmd.args([
            "--download-sections",
            &format!("*{}-{}", c.start, c.end),
            "--force-keyframes-at-cuts",
        ]);
    }
    let mut finished = None;
    report(if req.clip.is_some() {
        "Saving clip…"
    } else {
        "Downloading…"
    });
    execute(&mut cmd, cancel, |s| {
        if let Some(path) = s.strip_prefix("PLUNK_FILE ") {
            finished = Some(PathBuf::from(path));
        }
        if let Some(percent) = s.strip_prefix("PLUNK_PROGRESS ") {
            let pct = percent.trim();
            if pct.ends_with('%') {
                report(&format!("Downloading {pct}"));
            }
        }
    })?;
    let name = finished
        .as_deref()
        .and_then(Path::file_name)
        .ok_or("No finished file was reported.")?;
    let file = stage.path().join(name);
    if !file.is_file() || file.metadata().map_err(io_err)?.len() == 0 {
        return Err("The finished file is missing or empty.".into());
    }
    let target = folder.join(name);
    let tmp = TempPath::try_from_path(file).map_err(io_err)?;
    tmp.persist_noclobber(&target).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            format!("The file already exists: {}", target.display())
        } else {
            e.error.to_string()
        }
    })?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(
            clip("1:20:00", "82:30").unwrap(),
            Some(Clip {
                start: 4800,
                end: 4950
            })
        );
        assert_eq!(clip("", "").unwrap(), None);
        for (a, b) in [
            ("2", "1"),
            ("", "1"),
            ("0", "2:60"),
            ("-1", "20"),
            ("10", "10"),
        ] {
            assert!(clip(a, b).is_err())
        }
    }
    #[test]
    fn low_disk_space() {
        assert!(
            check_space(Some(8_000_000), 1_000_000)
                .unwrap_err()
                .contains("8 MiB needed")
        );
        assert!(check_space(None, 0).is_err());
        assert!(check_space(None, 1_000_000).is_ok());
        assert!(check_space(Some(100), 100).is_ok());
    }
    #[test]
    fn space_for_selected_clip_and_merge() {
        let meta = serde_json::json!({"duration":100,"requested_formats":[{"filesize":90000000},{"filesize":10000000}]});
        let bytes = estimated_bytes(&meta, Some(Clip { start: 40, end: 50 }), false).unwrap();
        assert!((22_000_000..=22_000_001).contains(&bytes));
        assert_eq!(estimated_bytes(&Value::Null, None, false), None);
    }
}
