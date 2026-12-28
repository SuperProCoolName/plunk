extern crate native_windows_gui as nwg;
use crate::{app_update, release};
use native_windows_derive::NwgUi;
use nwg::NativeUi;
use plunk::{BROWSERS, FormatChoice, InspectError, QUALITIES, Request, Settings, Theme, Video};
use std::{
    cell::{Cell, RefCell},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_CLIENTEDGE;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Download,
    History,
    Settings,
}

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
enum AppUpdate {
    Checked(Option<release::Release>),
    Downloaded(release::Binaries),
}
struct Job {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
    events: mpsc::Receiver<JobEvent>,
}

#[derive(Default, NwgUi)]
pub struct PlunkWindow {
    appearance: RefCell<Option<crate::appearance::Appearance>>,
    #[nwg_control(size:(540,460), center:true, title:"Plunk", flags:"WINDOW|VISIBLE|MINIMIZE_BOX")]
    #[nwg_events(OnInit:[PlunkWindow::init], OnWindowClose:[PlunkWindow::close])]
    window: nwg::Window,
    #[nwg_resource(family:"Segoe UI",size_absolute:27,weight:750)]
    heading_font: nwg::Font,
    #[nwg_resource(family:"Segoe UI",size_absolute:14,weight:600)]
    emphasis_font: nwg::Font,
    #[nwg_control(text:"Plunk",position:(24,18),size:(270,36),font:Some(&data.heading_font))]
    heading: nwg::Label,
    #[nwg_control(text:"History",position:(433,16),size:(83,34),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::show_history])]
    history_button: nwg::Button,
    #[nwg_control(text:"Settings",position:(341,16),size:(87,34),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::show_settings])]
    settings_button: nwg::Button,
    #[nwg_control(text:"Video link",position:(24,68),size:(230,20),font:Some(&data.emphasis_font))]
    url_label: nwg::Label,
    #[nwg_control(position:(24,90),size:(405,39),ex_flags:WS_EX_CLIENTEDGE,focus:true,placeholder_text:Some("https://…"))]
    #[nwg_events(OnTextInput:[PlunkWindow::clear_formats], OnKeyPress:[PlunkWindow::link_key(SELF, EVT_DATA)])]
    url: nwg::TextInput,
    #[nwg_control(text:"Paste",position:(437,90),size:(79,39),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::paste_link])]
    paste_button: nwg::Button,
    #[nwg_control(text:"",position:(24,145),size:(492,35),flags:"NONE",font:Some(&data.emphasis_font))]
    video_label: nwg::Label,
    #[nwg_control(text:"Format",position:(24,104),size:(492,20),font:Some(&data.emphasis_font))]
    quality_label: nwg::Label,
    #[nwg_control(position:(24,126),size:(492,39),enabled:false)]
    quality: nwg::ComboBox<String>,
    #[nwg_control(text:"›  Trim video",position:(24,176),size:(130,32),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::toggle_trim])]
    trim_button: nwg::Button,
    #[nwg_control(text:"Start time",position:(20,220),size:(235,20),flags:"NONE")]
    start_label: nwg::Label,
    #[nwg_control(position:(24,242),size:(242,34),ex_flags:WS_EX_CLIENTEDGE,flags:"TAB_STOP")]
    #[nwg_events(OnTextInput:[PlunkWindow::range_changed])]
    start: nwg::TextInput,
    #[nwg_control(text:"End time",position:(276,220),size:(244,20),flags:"NONE")]
    end_label: nwg::Label,
    #[nwg_control(position:(274,242),size:(242,34),ex_flags:WS_EX_CLIENTEDGE,flags:"TAB_STOP")]
    #[nwg_events(OnTextInput:[PlunkWindow::range_changed])]
    end: nwg::TextInput,
    #[nwg_control(text:"Use seconds, M:SS, or H:MM:SS.",position:(20,278),size:(500,21),flags:"NONE")]
    range_hint: nwg::Label,
    #[nwg_control(text:"Save to",position:(24,224),size:(492,20),font:Some(&data.emphasis_font))]
    folder_label: nwg::Label,
    #[nwg_control(position:(24,246),size:(405,39),ex_flags:WS_EX_CLIENTEDGE)]
    folder: nwg::TextInput,
    #[nwg_control(text:"Browse",position:(437,246),size:(79,39),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::browse])]
    browse_button: nwg::Button,
    #[nwg_control(text:"Show formats",position:(24,301),size:(492,43),font:Some(&data.emphasis_font))]
    #[nwg_events(OnButtonClick:[PlunkWindow::submit])]
    go: nwg::Button,
    #[nwg_control(position:(20,316),size:(392,10))]
    progress: nwg::ProgressBar,
    #[nwg_control(text:"Cancel",position:(430,301),size:(90,40),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::cancel])]
    cancel_button: nwg::Button,
    #[nwg_control(text:"",position:(20,352),size:(500,45))]
    status: nwg::Label,
    #[nwg_control(text:"Retry with browser",position:(20,402),size:(190,32),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::retry_sign_in])]
    retry_button: nwg::Button,
    #[nwg_control(text:"Open file",position:(20,402),size:(105,32),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::open_file])]
    open_file_button: nwg::Button,
    #[nwg_control(text:"Open folder",position:(137,402),size:(115,32),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::open_folder])]
    open_folder_button: nwg::Button,
    #[nwg_control(text:"Back",position:(20,14),size:(83,30),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::show_download])]
    back_button: nwg::Button,
    #[nwg_control(text:"",position:(118,21),size:(402,24),flags:"NONE")]
    page_label: nwg::Label,
    #[nwg_control(text:"Preferred quality",position:(20,70),size:(500,20),flags:"NONE")]
    preferred_label: nwg::Label,
    #[nwg_control(position:(20,94),size:(500,29),flags:"TAB_STOP")]
    quality_preference: nwg::ComboBox<String>,
    #[nwg_control(text:"Browser cookies",position:(20,145),size:(500,20),flags:"NONE")]
    browser_label: nwg::Label,
    #[nwg_control(position:(20,169),size:(500,29),flags:"TAB_STOP")]
    #[nwg_events(OnComboxBoxSelection:[PlunkWindow::clear_formats])]
    browser: nwg::ComboBox<String>,
    #[nwg_control(text:"Theme",position:(20,220),size:(500,20),flags:"NONE")]
    theme_label: nwg::Label,
    #[nwg_control(position:(20,244),size:(500,29),flags:"TAB_STOP")]
    #[nwg_events(OnComboxBoxSelection:[PlunkWindow::change_theme])]
    theme: nwg::ComboBox<String>,
    #[nwg_control(text:"Update yt-dlp",position:(20,296),size:(145,34),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::manual_update])]
    update_button: nwg::Button,
    #[nwg_control(text:"Check for Plunk updates",position:(177,296),size:(215,34),flags:"TAB_STOP")]
    #[nwg_events(OnButtonClick:[PlunkWindow::check_app_update])]
    app_update_button: nwg::Button,
    #[nwg_control(text:"",position:(20,341),size:(500,38),flags:"NONE")]
    app_update_status: nwg::Label,
    #[nwg_control(text:"No recent links",position:(20,70),size:(500,20),flags:"NONE")]
    history_empty: nwg::Label,
    #[nwg_control(position:(20,70),size:(500,240),flags:"TAB_STOP")]
    #[nwg_events(OnListBoxSelect:[PlunkWindow::history_selection], OnListBoxDoubleClick:[PlunkWindow::select_recent_link], OnKeyPress:[PlunkWindow::history_key(SELF, EVT_DATA)])]
    history: nwg::ListBox<String>,
    #[nwg_control(text:"Use link",position:(20,332),size:(115,34),flags:"TAB_STOP",enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::select_recent_link])]
    use_link_button: nwg::Button,
    #[nwg_resource(action:nwg::FileDialogAction::OpenDirectory)]
    chooser: nwg::FileDialog,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::update])]
    notice: nwg::Notice,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::update_finished])]
    update_notice: nwg::Notice,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::app_update_finished])]
    app_update_notice: nwg::Notice,
    job: RefCell<Option<Job>>,
    update_job: RefCell<Option<UpdateJob>>,
    app_update_job: RefCell<Option<mpsc::Receiver<Result<AppUpdate, String>>>>,
    app_release: RefCell<Option<release::Release>>,
    installing_app: Cell<bool>,
    last: RefCell<Option<PathBuf>>,
    initial_settings: RefCell<Option<Settings>>,
    video: RefCell<Option<Arc<Video>>>,
    formats: RefCell<Vec<FormatChoice>>,
    retry_browser: Cell<Option<usize>>,
    recent_links: RefCell<Vec<String>>,
    page: Cell<Page>,
    trim: Cell<bool>,
    busy: Cell<bool>,
    paste_handler: RefCell<Option<nwg::RawEventHandler>>,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::paste_link])]
    paste_notice: nwg::Notice,
}

impl PlunkWindow {
    fn init(&self) {
        let settings = Settings::path()
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        self.quality_preference
            .set_collection(QUALITIES.iter().map(|s| s.to_string()).collect());
        self.quality_preference
            .set_selection(Some(settings.quality));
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
        self.app_update_status
            .set_text(concat!("Plunk ", env!("CARGO_PKG_VERSION")));
        if let Ok(appearance) = crate::appearance::Appearance::bind(
            &self.window,
            &self.go,
            &self.trim_button,
            &[
                &self.settings_button,
                &self.history_button,
                &self.back_button,
            ],
            &[
                &self.paste_button,
                &self.browse_button,
                &self.cancel_button,
                &self.update_button,
                &self.app_update_button,
                &self.open_file_button,
                &self.open_folder_button,
                &self.retry_button,
                &self.use_link_button,
            ],
            &[&self.url, &self.start, &self.end, &self.folder],
            &[
                (&self.quality, 39),
                (&self.quality_preference, 29),
                (&self.browser, 29),
                (&self.theme, 29),
            ],
        ) {
            appearance.set(settings.theme);
            *self.appearance.borrow_mut() = Some(appearance);
        }
        let paste = self.paste_notice.sender();
        *self.paste_handler.borrow_mut() =
            nwg::bind_raw_event_handler(&self.url.handle, 0x10001, move |_, message, _, _| {
                if message == windows_sys::Win32::UI::WindowsAndMessaging::WM_PASTE {
                    paste.notice();
                    Some(0)
                } else {
                    None
                }
            })
            .ok();
        self.set_recent_links(plunk::recent_links());
        self.clear_formats();
        *self.initial_settings.borrow_mut() = Some(settings);
        if plunk::ytdlp_check_due() {
            self.start_update(false);
        }
    }

    fn show_download(&self) {
        self.page.set(Page::Download);
        self.layout();
        self.url.set_focus();
    }

    fn show_settings(&self) {
        self.page.set(Page::Settings);
        self.layout();
        self.back_button.set_focus();
    }

    fn show_history(&self) {
        self.page.set(Page::History);
        self.layout();
        if self.recent_links.borrow().is_empty() {
            self.back_button.set_focus();
        } else {
            self.history.set_focus();
        }
    }

    fn layout(&self) {
        let page = self.page.get();
        let main = page == Page::Download;
        let settings = page == Page::Settings;
        let history = page == Page::History;
        let busy = self.busy.get();
        let loaded = self.video.borrow().is_some();
        let trim = self.trim.get();
        let has_result = self.last.borrow().is_some();
        let retry = self.retry_browser.get().is_some();
        let has_history = !self.recent_links.borrow().is_empty();
        let metadata_space = if loaded { 34 } else { 0 };
        let trim_space = if trim { 90 } else { 0 };
        let format_y = 146 + metadata_space;
        let output_y = format_y + 120 + trim_space;
        let action_y = output_y + 77;
        let result_y = action_y + 96;

        self.quality_label.set_position(24, format_y);
        self.quality.set_position(24, format_y + 22);
        self.trim_button.set_position(24, format_y + 68);
        self.start_label.set_position(24, format_y + 112);
        self.end_label.set_position(274, format_y + 112);
        self.start.set_position(24, format_y + 134);
        self.end.set_position(274, format_y + 134);
        self.range_hint.set_position(24, format_y + 174);
        self.folder_label.set_position(24, output_y);
        self.folder.set_position(24, output_y + 23);
        self.browse_button.set_position(437, output_y + 23);
        self.go.set_position(24, action_y);
        self.progress.set_position(24, action_y + 15);
        self.cancel_button.set_position(426, action_y);
        self.status.set_position(24, action_y + 48);
        self.retry_button.set_position(24, result_y);
        self.open_file_button.set_position(24, result_y);
        self.open_folder_button.set_position(141, result_y);
        let height = if main {
            result_y
                + if !busy && (has_result || retry) {
                    50
                } else {
                    2
                }
        } else if settings || has_history {
            385
        } else {
            145
        };
        if self.window.size() != (540, height as u32) {
            self.window.set_size(540, height as u32);
        }

        self.heading.set_visible(main);
        self.history_button.set_visible(main);
        self.settings_button.set_visible(main);
        self.url_label.set_visible(main);
        self.url.set_visible(main);
        self.paste_button.set_visible(main);
        self.video_label.set_visible(main && loaded);
        self.quality_label.set_visible(main);
        self.quality.set_visible(main);
        self.trim_button.set_visible(main);
        self.start_label.set_visible(main && trim);
        self.start.set_visible(main && trim);
        self.end_label.set_visible(main && trim);
        self.end.set_visible(main && trim);
        self.range_hint.set_visible(main && trim);
        self.folder_label.set_visible(main);
        self.folder.set_visible(main);
        self.browse_button.set_visible(main);
        self.go.set_visible(main && !busy);
        self.progress.set_visible(main && busy);
        self.cancel_button.set_visible(main && busy);
        self.status.set_visible(main);
        self.retry_button.set_visible(main && !busy && retry);
        self.open_file_button
            .set_visible(main && !busy && has_result);
        self.open_folder_button
            .set_visible(main && !busy && has_result);
        self.back_button.set_visible(!main);
        self.page_label.set_visible(!main);
        self.page_label
            .set_text(if settings { "Settings" } else { "History" });
        self.preferred_label.set_visible(settings);
        self.quality_preference.set_visible(settings);
        self.browser_label.set_visible(settings);
        self.browser.set_visible(settings);
        self.theme_label.set_visible(settings);
        self.theme.set_visible(settings);
        self.update_button.set_visible(settings);
        self.app_update_button
            .set_visible(settings && cfg!(target_arch = "x86_64"));
        self.app_update_status.set_visible(settings);
        self.history_empty.set_visible(history && !has_history);
        self.history.set_visible(history && has_history);
        self.use_link_button.set_visible(history && has_history);
    }

    fn toggle_trim(&self) {
        let expanded = !self.trim.get();
        self.trim.set(expanded);
        self.trim_button.set_text(if expanded {
            "⌄  Trim video"
        } else {
            "›  Trim video"
        });
        self.range_changed();
        if expanded {
            self.start.set_focus();
        }
    }

    fn range_changed(&self) {
        if self.last.borrow_mut().take().is_some() {
            self.status.set_text("");
        }
        self.set_sign_in_retry(None);
        self.refresh_formats();
        self.layout();
    }

    fn clip(&self) -> Result<Option<plunk::Clip>, String> {
        if self.trim.get() {
            plunk::clip(&self.start.text(), &self.end.text())?
                .map(Some)
                .ok_or_else(|| "Enter a start and end time.".into())
        } else {
            Ok(None)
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
        self.history.set_collection(links.clone());
        self.history.set_selection(None);
        *self.recent_links.borrow_mut() = links;
        self.history_selection();
    }

    fn history_selection(&self) {
        self.use_link_button
            .set_enabled(self.history.selection().is_some());
    }

    fn select_recent_link(&self) {
        let link = self
            .history
            .selection()
            .and_then(|index| self.recent_links.borrow().get(index).cloned());
        if let Some(link) = link {
            self.show_download();
            self.fill_link(&link);
        }
    }

    fn history_key(&self, event: &nwg::EventData) {
        if event.on_key() == 13 {
            self.select_recent_link();
        }
    }

    fn link_key(&self, event: &nwg::EventData) {
        if event.on_key() == 13 && self.video.borrow().is_none() {
            self.submit();
        }
    }

    fn paste_link(&self) {
        if self.busy.get() || self.page.get() != Page::Download {
            return;
        }
        if let Some(link) = crate::clipboard::text()
            .as_deref()
            .and_then(plunk::video_link)
        {
            self.fill_link(&link);
        } else {
            self.status.set_text("Copy a video link first.");
        }
    }

    fn fill_link(&self, link: &str) {
        if self.url.text().trim() != link {
            self.url.set_text(link);
        }
        if self.video.borrow().is_none() {
            self.submit();
        }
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
        self.update_button.set_enabled(!self.installing_app.get());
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

    fn check_app_update(&self) {
        if self.app_update_job.borrow().is_some()
            || self.busy.get()
            || !cfg!(target_arch = "x86_64")
        {
            return;
        }
        let release = self.app_release.borrow_mut().take();
        let installing = release.is_some();
        self.installing_app.set(installing);
        self.app_update_button.set_enabled(false);
        self.back_button.set_enabled(!installing);
        self.update_button
            .set_enabled(!installing && self.update_job.borrow().is_none());
        self.app_update_status.set_text(if installing {
            "Downloading and verifying the update…"
        } else {
            "Checking GitHub for Plunk updates…"
        });
        let (sender, receiver) = mpsc::channel();
        let notice = self.app_update_notice.sender();
        *self.app_update_job.borrow_mut() = Some(receiver);
        thread::spawn(move || {
            let result = if let Some(release) = release {
                release.download().map(AppUpdate::Downloaded)
            } else {
                release::check().map(AppUpdate::Checked)
            };
            if sender.send(result).is_ok() {
                notice.notice();
            }
        });
    }

    fn app_update_finished(&self) {
        let Some(receiver) = self.app_update_job.borrow_mut().take() else {
            return;
        };
        let result = receiver
            .try_recv()
            .unwrap_or_else(|_| Err("The Plunk update did not finish. Try again.".into()));
        self.installing_app.set(false);
        self.back_button.set_enabled(true);
        self.update_button
            .set_enabled(self.update_job.borrow().is_none());
        self.app_update_button.set_enabled(true);
        self.app_update_button.set_text("Check for Plunk updates");
        match result {
            Ok(AppUpdate::Checked(Some(release))) => {
                self.app_update_status
                    .set_text(&format!("Plunk {} is available.", release.version));
                *self.app_release.borrow_mut() = Some(release);
                self.app_update_button.set_text("Install update");
            }
            Ok(AppUpdate::Checked(None)) => self.app_update_status.set_text(concat!(
                "Plunk ",
                env!("CARGO_PKG_VERSION"),
                " is up to date."
            )),
            Ok(AppUpdate::Downloaded(binaries)) => match app_update::start(binaries) {
                Ok(()) => self.close(),
                Err(error) => {
                    self.app_update_status
                        .set_text("Could not start the update.");
                    nwg::modal_error_message(&self.window, "Plunk update", &error.to_string());
                }
            },
            Err(error) => {
                self.app_update_status
                    .set_text("Plunk update failed. Try again.");
                nwg::modal_error_message(&self.window, "Plunk update", &error);
            }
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
        self.busy.set(busy);
        self.cancel_button.set_enabled(busy);
        self.url.set_enabled(!busy);
        self.paste_button.set_enabled(!busy);
        self.history_button.set_enabled(!busy);
        self.settings_button.set_enabled(!busy);
        self.trim_button.set_enabled(!busy);
        self.quality
            .set_enabled(!busy && !self.formats.borrow().is_empty());
        self.start.set_enabled(!busy);
        self.end.set_enabled(!busy);
        self.folder.set_enabled(!busy);
        self.browse_button.set_enabled(!busy);
        self.layout();
        if busy {
            self.cancel_button.set_focus();
        }
    }

    fn clear_formats(&self) {
        self.video.borrow_mut().take();
        self.formats.borrow_mut().clear();
        self.last.borrow_mut().take();
        self.set_sign_in_retry(None);
        self.quality
            .set_collection(vec!["No formats loaded".into()]);
        self.quality.set_selection(Some(0));
        self.quality.set_enabled(false);
        self.quality_label.set_text("Format");
        self.go.set_text("Show formats");
        self.go
            .set_enabled(!self.busy.get() && !self.url.text().trim().is_empty());
        self.status.set_text("");
        self.layout();
    }

    fn set_sign_in_retry(&self, browser: Option<usize>) {
        self.retry_browser.set(browser);
        if let Some(browser) = browser {
            self.retry_button
                .set_text(&format!("Retry with {}", BROWSERS[browser]));
        }
    }

    fn show_video(&self, video: &Video) {
        let title = video.title().unwrap_or("Video").replace(['\n', '\r'], " ");
        let duration = video
            .duration()
            .map(|seconds| {
                let hours = seconds / 3600;
                let minutes = seconds / 60 % 60;
                let seconds = seconds % 60;
                if hours > 0 {
                    format!("  ·  {hours}:{minutes:02}:{seconds:02}")
                } else {
                    format!("  ·  {minutes}:{seconds:02}")
                }
            })
            .unwrap_or_default();
        self.video_label.set_text(&format!("{title}{duration}"));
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
        let result = self.clip().and_then(|clip| video.formats(clip));
        let preferred = self.quality_preference.selection().unwrap_or(0);
        match result {
            Ok(formats) => {
                let selection = previous
                    .and_then(|key| {
                        formats
                            .iter()
                            .position(|choice| (choice.height, choice.audio_only) == key)
                    })
                    .or_else(|| match preferred {
                        3 => formats.iter().position(|choice| choice.audio_only),
                        1 | 2 => {
                            let limit = if preferred == 1 { 1080 } else { 720 };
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
                self.quality.set_enabled(true);
                self.go.set_enabled(true);
                self.status.set_text(if video.can_convert() {
                    "Ready to download"
                } else {
                    "Run Setup tools.cmd to enable merging, clips and MP3."
                });
            }
            Err(error) => {
                if self.formats.borrow().is_empty() {
                    self.quality
                        .set_collection(vec!["No formats available".into()]);
                    self.quality.set_selection(Some(0));
                }
                self.quality.set_enabled(false);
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
        let Some(url) = plunk::video_link(&self.url.text()) else {
            self.status.set_text("Enter a valid video link.");
            self.url.set_focus();
            return;
        };
        let selection = self.quality.selection().unwrap_or(0);
        let video = self.video.borrow().clone();
        let clip = if video.is_some() {
            match self.clip() {
                Ok(clip) => clip,
                Err(error) => {
                    self.status.set_text(&error);
                    self.start.set_focus();
                    return;
                }
            }
        } else {
            None
        };
        let request = Request {
            url,
            folder: self.folder.text().trim().into(),
            clip,
            quality: self.quality_preference.selection().unwrap_or(0),
            browser: browser.unwrap_or_else(|| self.browser.selection().unwrap_or(0)),
        };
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
            None
        };
        let (tx, rx) = mpsc::channel();
        let notice = self.notice.sender();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.set_sign_in_retry(None);
        self.last.borrow_mut().take();
        self.progress.set_pos(0);
        self.set_busy(true);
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
                JobEvent::Status(line) => {
                    let cancelled = self
                        .job
                        .borrow()
                        .as_ref()
                        .is_some_and(|job| job.cancel.load(Ordering::Acquire));
                    if !cancelled {
                        if let Some(percent) = line
                            .strip_prefix("Downloading ")
                            .and_then(|percent| percent.trim().strip_suffix('%'))
                            .and_then(|percent| percent.trim().parse::<f32>().ok())
                        {
                            self.progress
                                .set_pos(percent.clamp(0.0, 100.0).round() as u32);
                        }
                        self.status.set_text(&line);
                    }
                }
                JobEvent::Formats(result) => {
                    self.finish_job();
                    match result {
                        Ok(video) => {
                            self.show_video(&video);
                            *self.video.borrow_mut() = Some(Arc::new(video));
                            self.quality_label.set_text("Format and estimated size");
                            self.go.set_text("Download");
                            self.refresh_formats();
                            self.layout();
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
                            *self.last.borrow_mut() = Some(path);
                            self.layout();
                            self.open_file_button.set_focus();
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
        self.layout();
        if retry.is_some() {
            self.status.set_text("This video needs a signed-in session. Sign in to the site in your browser, then retry.");
            self.retry_button.set_focus();
            return;
        }
        self.status.set_text(error);
        if error.len() > 140 {
            nwg::modal_error_message(&self.window, title, error);
        }
        if self.go.enabled() {
            self.go.set_focus();
        }
    }
    fn cancel(&self) {
        if let Some(j) = self.job.borrow().as_ref() {
            j.cancel.store(true, Ordering::Release);
            self.cancel_button.set_enabled(false);
            self.status.set_text("Cancelling…");
        }
    }
    fn open_file(&self) {
        if let Some(path) = self.last.borrow().as_deref() {
            self.open(path);
        }
    }

    fn open_folder(&self) {
        if let Some(path) = self.last.borrow().as_deref().and_then(Path::parent) {
            self.open(path);
        }
    }

    fn open(&self, path: &Path) {
        use windows_sys::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::w,
        };

        let mut path: Vec<u16> = path.as_os_str().encode_wide().collect();
        let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
        let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
        if path.starts_with(&unc) {
            path.drain(2..unc.len());
        } else if path.get(5) == Some(&u16::from(b':')) && path.starts_with(&verbatim) {
            path.drain(..verbatim.len());
        }
        path.push(0);
        let result = unsafe {
            ShellExecuteW(
                self.window.handle.hwnd().unwrap().cast(),
                w!("open"),
                path.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            self.status
                .set_text("Windows could not open this location.");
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
            quality: self.quality_preference.selection().unwrap_or(0),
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
        if let Some(handler) = self.paste_handler.borrow_mut().take() {
            let _ = nwg::unbind_raw_event_handler(&handler);
        }
        self.appearance.borrow_mut().take();
        nwg::stop_thread_dispatch();
    }
}
pub fn run(restart: Option<app_update::Restart>) {
    if let Err(e) = nwg::init() {
        nwg::simple_message("Plunk", &e.to_string());
        return;
    }
    let _ = nwg::Font::set_global_family("Segoe UI");
    match PlunkWindow::build_ui(Default::default()) {
        Ok(_window) => {
            if let Some(restart) = restart {
                restart.window_ready();
            }
            nwg::dispatch_thread_events();
        }
        Err(e) => {
            nwg::simple_message("Plunk", &e.to_string());
        }
    }
}
