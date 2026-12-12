use plunk::{AUTOMATIC_BROWSER, BROWSERS, Request};
use std::{
    env,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
const HELP: &str = "plunk-cli [--cut START-END] [--out FOLDER] [--quality best|1080|720|mp3] [--cookies auto|firefox|chrome|edge|brave|none] URL\nplunk-cli --update";
fn run() -> Result<(), String> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args == ["--update"] {
        let cancel = cancel_on_interrupt()?;
        if let Some(message) = plunk::update_ytdlp(true, &cancel)? {
            println!("{message}");
        }
        return Ok(());
    }
    let mut args = args.into_iter();
    let mut url = None;
    let mut folder = plunk::default_folder();
    let mut clip = None;
    let mut quality = 0;
    let mut browser = 0;
    while let Some(arg) = args.next() {
        let mut next = || args.next().ok_or_else(|| format!("{arg} needs a value."));
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--cut" => {
                let v = next()?;
                let (a, b) = v.split_once('-').ok_or("Use --cut START-END.")?;
                clip = Some(plunk::clip(a, b)?.ok_or("Enter both clip times.")?);
            }
            "--out" => folder = PathBuf::from(next()?),
            "--quality" => {
                quality = match next()?.as_str() {
                    "best" => 0,
                    "1080" => 1,
                    "720" => 2,
                    "mp3" => 3,
                    _ => return Err("Use best, 1080, 720 or mp3.".into()),
                }
            }
            "--cookies" => {
                let name = next()?;
                browser = match name.to_ascii_lowercase().as_str() {
                    "none" => 0,
                    "auto" => AUTOMATIC_BROWSER,
                    _ => BROWSERS
                        .iter()
                        .position(|v| v.eq_ignore_ascii_case(&name))
                        .ok_or("Unknown browser.")?,
                };
            }
            _ if arg.starts_with('-') || url.is_some() => return Err(HELP.into()),
            _ => url = Some(arg),
        }
    }
    let req = Request {
        url: url.ok_or(HELP)?,
        folder,
        quality,
        browser,
        clip,
    };
    let cancel = cancel_on_interrupt()?;
    let saved = plunk::download(&req, &cancel, |s| eprintln!("{s}"))?;
    println!("{}", saved.display());
    Ok(())
}
fn cancel_on_interrupt() -> Result<Arc<AtomicBool>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let handle = cancel.clone();
    ctrlc::set_handler(move || handle.store(true, Ordering::Release)).map_err(|e| e.to_string())?;
    Ok(cancel)
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
