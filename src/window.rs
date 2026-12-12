extern crate native_windows_gui as nwg;
use native_windows_derive::NwgUi;
use nwg::NativeUi;
use plunk::{BROWSERS, FormatChoice, InspectError, QUALITIES, Request, Settings, Theme, Video};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

enum JobEvent {
    Status(String),
    Formats(Result<Video, InspectError>),
    Saved(Result<PathBuf, String>, Option<Vec<String>>),
}
struct UpdateJob {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
    result: mpsc::Receiver<Result<Option<String>, String>>,
    manual: bool,
}
struct Job {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
    events: mpsc::Receiver<JobEvent>,
}

#[derive(Default, NwgUi)]
pub struct PlunkWindow {
    appearance: RefCell<Option<crate::appearance::Appearance>>,
    #[nwg_control(size:(550,568), center:true, title:"Plunk", flags:"WINDOW|VISIBLE|MINIMIZE_BOX")]
    #[nwg_events(OnInit:[PlunkWindow::init], OnWindowClose:[PlunkWindow::close])]
    window: nwg::Window,
    #[nwg_control(text:"Video link",position:(20,14),size:(508,20))]
    url_label: nwg::Label,
    #[nwg_control(position:(20,36),size:(405,29),focus:true)]
    #[nwg_events(OnTextInput:[PlunkWindow::clear_formats])]
    url: nwg::TextInput,
    #[nwg_control(text:"Paste link",position:(437,36),size:(93,29))]
    #[nwg_events(OnButtonClick:[PlunkWindow::paste_link])]
    paste_button: nwg::Button,
    #[nwg_control(text:"Recent links",position:(20,76),size:(510,20))]
    history_label: nwg::Label,
    #[nwg_control(position:(20,98),size:(510,26))]
    #[nwg_events(OnComboxBoxSelection:[PlunkWindow::select_recent_link])]
    history: nwg::ComboBox<String>,
    #[nwg_control(text:"Preferred quality",position:(20,147),size:(305,20))]
    quality_label: nwg::Label,
    #[nwg_control(position:(20,169),size:(306,26))]
    quality: nwg::ComboBox<String>,
    #[nwg_control(text:"Browser cookies",position:(345,147),size:(185,20))]
    browser_label: nwg::Label,
    #[nwg_control(position:(345,169),size:(185,26))]
    #[nwg_events(OnComboxBoxSelection:[PlunkWindow::clear_formats])]
    browser: nwg::ComboBox<String>,
    #[nwg_control(text:"Start time (optional)",position:(20,215),size:(245,20))]
    start_label: nwg::Label,
    #[nwg_control(position:(20,237),size:(245,27))]
    #[nwg_events(OnTextInput:[PlunkWindow::refresh_formats])]
    start: nwg::TextInput,
    #[nwg_control(text:"End time (optional)",position:(285,215),size:(245,20))]
    end_label: nwg::Label,
    #[nwg_control(position:(285,237),size:(245,27))]
    #[nwg_events(OnTextInput:[PlunkWindow::refresh_formats])]
    end: nwg::TextInput,
    #[nwg_control(text:"Use seconds or H:MM:SS. Leave both empty for the full video.",position:(20,268),size:(510,24))]
    range_hint: nwg::Label,
    #[nwg_control(text:"Save to",position:(20,303),size:(500,20))]
    folder_label: nwg::Label,
    #[nwg_control(position:(20,325),size:(407,28))]
    folder: nwg::TextInput,
    #[nwg_control(text:"Browse…",position:(437,325),size:(93,28))]
    #[nwg_events(OnButtonClick:[PlunkWindow::browse])]
    browse_button: nwg::Button,
    #[nwg_control(text:"Show formats",position:(20,372),size:(130,33))]
    #[nwg_events(OnButtonClick:[PlunkWindow::submit])]
    go: nwg::Button,
    #[nwg_control(text:"Cancel",position:(160,372),size:(80,33),enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::cancel])]
    cancel_button: nwg::Button,
    #[nwg_control(text:"Update yt-dlp",position:(255,372),size:(145,33))]
    #[nwg_events(OnButtonClick:[PlunkWindow::manual_update])]
    update_button: nwg::Button,
    #[nwg_control(text:"Open folder",position:(415,372),size:(115,33),enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::open])]
    open_button: nwg::Button,
    #[nwg_control(text:"",position:(20,415),size:(510,48))]
    status: nwg::Label,
    #[nwg_control(text:"Retry with browser",position:(20,466),size:(190,32),enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::retry_sign_in])]
    retry_button: nwg::Button,
    #[nwg_control(text:"Theme",position:(345,515),size:(62,22))]
    theme_label: nwg::Label,
    #[nwg_control(position:(415,510),size:(115,26))]
    #[nwg_events(OnComboxBoxSelection:[PlunkWindow::change_theme])]
    theme: nwg::ComboBox<String>,
    #[nwg_resource(action:nwg::FileDialogAction::OpenDirectory)]
    chooser: nwg::FileDialog,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::update])]
    notice: nwg::Notice,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::update_finished])]
    update_notice: nwg::Notice,
    job: RefCell<Option<Job>>,
    update_job: RefCell<Option<UpdateJob>>,
    last: RefCell<Option<PathBuf>>,
    initial_settings: RefCell<Option<Settings>>,
    preferred: Cell<usize>,
    video: RefCell<Option<Arc<Video>>>,
    formats: RefCell<Vec<FormatChoice>>,
    retry_browser: Cell<Option<usize>>,
    recent_links: RefCell<Vec<String>>,
}

impl PlunkWindow {
    fn init(&self) {
        self.set_sign_in_retry(None);
        self.set_recent_links(plunk::recent_links());
        let settings = Settings::path()
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        self.quality
            .set_collection(QUALITIES.iter().map(|s| s.to_string()).collect());
        self.quality.set_selection(Some(settings.quality));
        self.browser
            .set_collection(BROWSERS.iter().map(|s| s.to_string()).collect());
        self.browser.set_selection(Some(settings.browser));
        self.folder.set_text(&settings.folder.to_string_lossy());
        self.theme.set_collection(
            Theme::OPTIONS
                .iter()
                .map(|theme| theme.label().into())
                .collect(),
        );
        self.theme.set_selection(
            Theme::OPTIONS
                .iter()
                .position(|theme| *theme == settings.theme),
        );
        if let Ok(appearance) = crate::appearance::Appearance::bind(
            &self.window,
            &self.go,
            &[
                &self.paste_button,
                &self.browse_button,
                &self.go,
                &self.cancel_button,
                &self.update_button,
                &self.open_button,
                &self.retry_button,
            ],
            &[&self.url, &self.start, &self.end, &self.folder],
        ) {
            appearance.set(settings.theme);
            *self.appearance.borrow_mut() = Some(appearance);
        }
        *self.initial_settings.borrow_mut() = Some(settings);
        if plunk::ytdlp_check_due() {
            self.start_update(false);
        }
    }

    fn selected_theme(&self) -> Theme {
        self.theme
            .selection()
            .and_then(|index| Theme::OPTIONS.get(index))
            .copied()
            .unwrap_or_default()
    }

    fn change_theme(&self) {
        if let Some(appearance) = self.appearance.borrow().as_ref() {
            appearance.set(self.selected_theme());
        }
    }

    fn set_recent_links(&self, links: Vec<String>) {
        let empty = links.is_empty();
        let prompt = if empty {
            "No recent links"
        } else {
            "Choose a recent link"
        };
        let labels = std::iter::once(prompt.to_string())
            .chain(links.iter().cloned())
            .collect();
        self.history.set_collection(labels);
        self.history.set_selection(Some(0));
        self.history.set_enabled(!empty);
        *self.recent_links.borrow_mut() = links;
    }

    fn select_recent_link(&self) {
        let Some(index) = self
            .history
            .selection()
            .and_then(|index| index.checked_sub(1))
        else {
            return;
        };
        if let Some(link) = self.recent_links.borrow().get(index) {
            self.fill_link(link);
        }
        self.history.set_selection(Some(0));
    }

    fn paste_link(&self) {
        if let Some(link) = crate::clipboard::text()
            .as_deref()
            .and_then(plunk::video_link)
        {
            self.fill_link(&link);
        } else {
            self.status
                .set_text("Copy one HTTP or HTTPS video link, then click Paste link.");
        }
    }

    fn fill_link(&self, link: &str) {
        if self.url.text().trim() != link {
            self.url.set_text(link);
            self.clear_formats();
        }
        if self.video.borrow().is_none() {
            self.status
                .set_text("Click Show formats to check this link.");
        }
        self.url.set_focus();
    }
    fn manual_update(&self) {
        self.start_update(true);
    }

    fn start_update(&self, manual: bool) {
        if self.update_job.borrow().is_some() {
            return;
        }
        let (sender, result) = mpsc::channel();
        let notice = self.update_notice.sender();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.update_button.set_enabled(false);
        self.update_button.set_text("Checking yt-dlp…");
        let worker = thread::spawn(move || {
            let _ = sender.send(plunk::update_ytdlp(manual, &flag));
            notice.notice();
        });
        *self.update_job.borrow_mut() = Some(UpdateJob {
            cancel,
            worker,
            result,
            manual,
        });
    }

    fn update_finished(&self) {
        let Some(job) = self.update_job.borrow_mut().take() else {
            return;
        };
        let _ = job.worker.join();
        self.update_button.set_enabled(true);
        self.update_button.set_text("Update yt-dlp");
        if job.manual {
            match job.result.try_recv() {
                Ok(Ok(Some(message))) => {
                    nwg::modal_info_message(&self.window, "Update yt-dlp", &message)
                }
                Ok(Err(error)) => nwg::modal_error_message(&self.window, "Update yt-dlp", &error),
                _ => nwg::modal_error_message(
                    &self.window,
                    "Update yt-dlp",
                    "Could not check for updates. Try again.",
                ),
            };
        }
    }
    fn browse(&self) {
        if self.chooser.run(Some(&self.window)) {
            if let Ok(p) = self.chooser.get_selected_item() {
                self.folder.set_text(&p.to_string_lossy());
            }
        }
    }
    fn set_busy(&self, busy: bool) {
        self.go.set_enabled(
            !busy && (self.video.borrow().is_none() || !self.formats.borrow().is_empty()),
        );
        self.cancel_button.set_enabled(busy);
        self.quality.set_enabled(!busy);
        self.browser.set_enabled(!busy);
        self.url.set_enabled(!busy);
        self.paste_button.set_enabled(!busy);
        self.history
            .set_enabled(!busy && !self.recent_links.borrow().is_empty());
        self.start.set_enabled(!busy);
        self.end.set_enabled(!busy);
        self.folder.set_enabled(!busy);
        self.browse_button.set_enabled(!busy);
    }
    fn clear_formats(&self) {
        let had_retry = self.retry_browser.get().is_some();
        self.set_sign_in_retry(None);
        if self.video.borrow_mut().take().is_some() {
            self.formats.borrow_mut().clear();
            self.quality
                .set_collection(QUALITIES.iter().map(|s| s.to_string()).collect());
            self.quality.set_selection(Some(self.preferred.get()));
            self.quality_label.set_text("Preferred quality");
            self.go.set_text("Show formats");
            self.go.set_enabled(true);
            self.status.set_text("");
        } else if had_retry {
            self.status.set_text("");
        }
    }

    fn set_sign_in_retry(&self, browser: Option<usize>) {
        self.retry_browser.set(browser);
        if let Some(browser) = browser {
            self.retry_button
                .set_text(&format!("Retry with {}", BROWSERS[browser]));
        }
        self.retry_button.set_visible(browser.is_some());
        self.retry_button.set_enabled(browser.is_some());
    }

    fn refresh_formats(&self) {
        let Some(video) = self.video.borrow().clone() else {
            return;
        };
        let previous = self.quality.selection().and_then(|index| {
            self.formats
                .borrow()
                .get(index)
                .map(|choice| (choice.height, choice.audio_only))
        });
        let result =
            plunk::clip(&self.start.text(), &self.end.text()).and_then(|clip| video.formats(clip));
        match result {
            Ok(formats) => {
                let selection = previous
                    .and_then(|key| {
                        formats
                            .iter()
                            .position(|choice| (choice.height, choice.audio_only) == key)
                    })
                    .or_else(|| match self.preferred.get() {
                        3 => formats.iter().position(|choice| choice.audio_only),
                        1 | 2 => {
                            let limit = if self.preferred.get() == 1 { 1080 } else { 720 };
                            formats.iter().position(|choice| {
                                choice.height.is_some_and(|height| height <= limit)
                            })
                        }
                        _ => None,
                    })
                    .unwrap_or(0);
                self.quality
                    .set_collection(formats.iter().map(|choice| choice.label.clone()).collect());
                self.quality.set_selection(Some(selection));
                *self.formats.borrow_mut() = formats;
                self.go.set_enabled(true);
                let source = if let Some(browser) = video.browser() {
                    format!("Using {browser} cookies.")
                } else {
                    "Signed out.".to_string()
                };
                let next = if video.can_convert() {
                    "Choose a format, then click Download."
                } else {
                    "Run Setup tools.cmd to enable merging, clips and MP3."
                };
                self.status.set_text(&format!("{source} {next}"));
            }
            Err(error) => {
                self.formats.borrow_mut().clear();
                self.quality.set_collection(Vec::new());
                self.go.set_enabled(false);
                self.status.set_text(&error);
            }
        }
    }

    fn submit(&self) {
        self.submit_with_browser(None);
    }

    fn retry_sign_in(&self) {
        if let Some(browser) = self.retry_browser.get() {
            self.clear_formats();
            self.submit_with_browser(Some(browser));
        }
    }

    fn submit_with_browser(&self, browser: Option<usize>) {
        if self.job.borrow().is_some() {
            return;
        }
        let clip = match plunk::clip(&self.start.text(), &self.end.text()) {
            Ok(c) => c,
            Err(e) => {
                self.status.set_text(&e);
                self.start.set_focus();
                return;
            }
        };
        let selection = self.quality.selection().unwrap_or(0);
        let request = Request {
            url: self.url.text(),
            folder: self.folder.text().into(),
            clip,
            quality: selection,
            browser: browser.unwrap_or_else(|| self.browser.selection().unwrap_or(0)),
        };
        let video = self.video.borrow().clone();
        let format = if video.is_some() {
            if request.folder.as_os_str().is_empty() {
                self.status.set_text("Choose a destination folder.");
                self.folder.set_focus();
                return;
            }
            let Some(format) = self.formats.borrow().get(selection).cloned() else {
                return;
            };
            Some(format)
        } else {
            self.preferred.set(selection);
            None
        };
        let (tx, rx) = mpsc::channel();
        let notice = self.notice.sender();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.set_sign_in_retry(None);
        self.set_busy(true);
        self.open_button.set_enabled(false);
        self.last.borrow_mut().take();
        self.status.set_text(if video.is_some() {
            "Starting…"
        } else {
            "Reading video information…"
        });
        let worker = thread::spawn(move || {
            let event = if let (Some(video), Some(format)) = (video, format) {
                let result = video.download(&request, &format, &flag, |line| {
                    let _ = tx.send(JobEvent::Status(line.into()));
                    notice.notice();
                });
                let links = if result.is_ok() {
                    plunk::remember_link(&request.url).ok().flatten()
                } else {
                    None
                };
                JobEvent::Saved(result, links)
            } else {
                JobEvent::Formats(plunk::inspect(&request, &flag))
            };
            let _ = tx.send(event);
            notice.notice();
        });
        *self.job.borrow_mut() = Some(Job {
            cancel,
            worker,
            events: rx,
        });
    }
    fn update(&self) {
        let rows: Vec<_> = self
            .job
            .borrow()
            .as_ref()
            .map(|j| j.events.try_iter().collect())
            .unwrap_or_default();
        for row in rows {
            match row {
                JobEvent::Status(line) => self.status.set_text(&line),
                JobEvent::Formats(result) => {
                    self.finish_job();
                    match result {
                        Ok(video) => {
                            *self.video.borrow_mut() = Some(Arc::new(video));
                            self.quality_label.set_text("Format and estimated size");
                            self.go.set_text("Download");
                            self.refresh_formats();
                            if !self.formats.borrow().is_empty() {
                                self.quality.set_focus();
                            }
                        }
                        Err(error) => self.show_video_error(
                            "Show formats",
                            &error.message,
                            error.retry_browser,
                        ),
                    }
                }
                JobEvent::Saved(result, links) => {
                    self.finish_job();
                    if let Some(links) = links {
                        self.set_recent_links(links);
                    }
                    match result {
                        Ok(path) => {
                            self.status.set_text(&format!(
                                "Saved {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ));
                            self.open_button.set_enabled(true);
                            *self.last.borrow_mut() = Some(path);
                        }
                        Err(error) => {
                            let retry = self
                                .video
                                .borrow()
                                .as_ref()
                                .and_then(|video| video.sign_in_browser(&error));
                            self.show_video_error("Download", &error, retry);
                        }
                    }
                }
            }
        }
    }
    fn finish_job(&self) {
        if let Some(job) = self.job.borrow_mut().take() {
            let _ = job.worker.join();
        }
        self.set_busy(false);
    }

    fn show_video_error(&self, title: &str, error: &str, retry: Option<usize>) {
        self.set_sign_in_retry(retry);
        if retry.is_some() {
            self.status.set_text("This video needs a signed-in session. Sign in to the site in your browser, then retry.");
            self.retry_button.set_focus();
            return;
        }
        self.status.set_text(error);
        if error.len() > 140 {
            nwg::modal_error_message(&self.window, title, error);
        }
    }
    fn cancel(&self) {
        if let Some(j) = self.job.borrow().as_ref() {
            j.cancel.store(true, Ordering::Release);
            self.cancel_button.set_enabled(false);
            self.status.set_text("Cancelling…");
        }
    }
    fn open(&self) {
        if let Some(path) = self.last.borrow().as_ref().and_then(|p| p.parent()) {
            // Use the ordinary drive form for Explorer, even when the filesystem uses verbatim paths.
            let folder = path.to_string_lossy();
            let folder = if let Some(unc) = folder.strip_prefix(r"\\?\UNC\") {
                format!(r"\\{unc}")
            } else {
                folder.trim_start_matches(r"\\?\").to_string()
            };
            if let Err(e) = Command::new("explorer.exe").arg(folder).spawn() {
                self.status.set_text(&e.to_string());
            }
        }
    }
    fn close(&self) {
        if let Some(job) = self.update_job.borrow_mut().take() {
            job.cancel.store(true, Ordering::Release);
            let _ = job.worker.join();
        }
        if let Some(j) = self.job.borrow_mut().take() {
            j.cancel.store(true, Ordering::Release);
            let _ = j.worker.join();
        }
        let folder = self.folder.text();
        let folder = if folder.trim().is_empty() {
            plunk::default_folder()
        } else {
            let folder = PathBuf::from(folder);
            std::path::absolute(&folder).unwrap_or(folder)
        };
        let settings = Settings {
            folder,
            quality: if self.video.borrow().is_some() {
                self.preferred.get()
            } else {
                self.quality.selection().unwrap_or(0)
            },
            browser: self.browser.selection().unwrap_or(0),
            theme: self.selected_theme(),
        };
        if self.initial_settings.borrow().as_ref() != Some(&settings)
            && let Some(path) = Settings::path()
            && let Err(error) = settings.save(&path)
        {
            nwg::modal_error_message(
                &self.window,
                "Plunk settings",
                &format!(
                    "Could not save your preferences. Check access to {}.\n\n{error}",
                    path.display()
                ),
            );
        }
        self.appearance.borrow_mut().take();
        nwg::stop_thread_dispatch();
    }
}
pub fn run() {
    if let Err(e) = nwg::init() {
        nwg::simple_message("Plunk", &e.to_string());
        return;
    }
    let _ = nwg::Font::set_global_family("Segoe UI");
    match PlunkWindow::build_ui(Default::default()) {
        Ok(_window) => nwg::dispatch_thread_events(),
        Err(e) => {
            nwg::simple_message("Plunk", &e.to_string());
        }
    }
}
