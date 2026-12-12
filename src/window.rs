extern crate native_windows_gui as nwg;
use native_windows_derive::NwgUi;
use nwg::NativeUi;
use plunk::{BROWSERS, QUALITIES, Request, Settings};
use std::{
    cell::RefCell,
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
    Done(Result<PathBuf, String>),
}
struct Job {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
    events: mpsc::Receiver<JobEvent>,
}

#[derive(Default, NwgUi)]
pub struct PlunkWindow {
    #[nwg_control(size:(550,415), center:true, title:"Plunk", flags:"WINDOW|VISIBLE|MINIMIZE_BOX")]
    #[nwg_events(OnInit:[PlunkWindow::init], OnWindowClose:[PlunkWindow::close])]
    window: nwg::Window,
    #[nwg_control(text:"Video link",position:(20,14),size:(508,20))]
    url_label: nwg::Label,
    #[nwg_control(position:(20,36),size:(510,29),focus:true)]
    url: nwg::TextInput,
    #[nwg_control(text:"Quality",position:(20,81),size:(244,20))]
    quality_label: nwg::Label,
    #[nwg_control(position:(20,103),size:(245,26))]
    quality: nwg::ComboBox<String>,
    #[nwg_control(text:"Browser cookies",position:(285,81),size:(245,20))]
    browser_label: nwg::Label,
    #[nwg_control(position:(285,103),size:(245,26))]
    browser: nwg::ComboBox<String>,
    #[nwg_control(text:"Start time (optional)",position:(20,149),size:(245,20))]
    start_label: nwg::Label,
    #[nwg_control(position:(20,171),size:(245,27))]
    start: nwg::TextInput,
    #[nwg_control(text:"End time (optional)",position:(285,149),size:(245,20))]
    end_label: nwg::Label,
    #[nwg_control(position:(285,171),size:(245,27))]
    end: nwg::TextInput,
    #[nwg_control(text:"Use seconds or H:MM:SS. Leave both empty for the full video.",position:(20,202),size:(510,24))]
    range_hint: nwg::Label,
    #[nwg_control(text:"Save to",position:(20,237),size:(500,20))]
    folder_label: nwg::Label,
    #[nwg_control(position:(20,259),size:(407,28))]
    folder: nwg::TextInput,
    #[nwg_control(text:"Browse…",position:(437,259),size:(93,28))]
    #[nwg_events(OnButtonClick:[PlunkWindow::browse])]
    browse_button: nwg::Button,
    #[nwg_control(text:"Download",position:(20,306),size:(130,33))]
    #[nwg_events(OnButtonClick:[PlunkWindow::download])]
    go: nwg::Button,
    #[nwg_control(text:"Cancel",position:(160,306),size:(80,33),enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::cancel])]
    cancel_button: nwg::Button,
    #[nwg_control(text:"Open folder",position:(415,306),size:(115,33),enabled:false)]
    #[nwg_events(OnButtonClick:[PlunkWindow::open])]
    open_button: nwg::Button,
    #[nwg_control(text:"",position:(20,349),size:(510,61))]
    status: nwg::Label,
    #[nwg_resource(action:nwg::FileDialogAction::OpenDirectory)]
    chooser: nwg::FileDialog,
    #[nwg_control]
    #[nwg_events(OnNotice:[PlunkWindow::update])]
    notice: nwg::Notice,
    job: RefCell<Option<Job>>,
    last: RefCell<Option<PathBuf>>,
    initial_settings: RefCell<Option<Settings>>,
}

impl PlunkWindow {
    fn init(&self) {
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
        *self.initial_settings.borrow_mut() = Some(settings);
    }
    fn browse(&self) {
        if self.chooser.run(Some(&self.window)) {
            if let Ok(p) = self.chooser.get_selected_item() {
                self.folder.set_text(&p.to_string_lossy());
            }
        }
    }
    fn set_busy(&self, busy: bool) {
        self.go.set_enabled(!busy);
        self.cancel_button.set_enabled(busy);
        self.quality.set_enabled(!busy);
        self.browser.set_enabled(!busy);
        self.url.set_enabled(!busy);
        self.start.set_enabled(!busy);
        self.end.set_enabled(!busy);
        self.folder.set_enabled(!busy);
        self.browse_button.set_enabled(!busy);
    }
    fn download(&self) {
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
        let request = Request {
            url: self.url.text(),
            folder: self.folder.text().into(),
            clip,
            quality: self.quality.selection().unwrap_or(0),
            browser: self.browser.selection().unwrap_or(0),
        };
        let (tx, rx) = mpsc::channel();
        let notice = self.notice.sender();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.set_busy(true);
        self.open_button.set_enabled(false);
        self.last.borrow_mut().take();
        self.status.set_text("Starting…");
        let worker = thread::spawn(move || {
            let result = plunk::download(&request, &flag, |line| {
                let _ = tx.send(JobEvent::Status(line.into()));
                notice.notice();
            });
            let _ = tx.send(JobEvent::Done(result));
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
                JobEvent::Done(result) => {
                    if let Some(j) = self.job.borrow_mut().take() {
                        let _ = j.worker.join();
                    }
                    self.set_busy(false);
                    match result {
                        Ok(path) => {
                            self.status.set_text(&format!(
                                "Saved {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ));
                            self.open_button.set_enabled(true);
                            *self.last.borrow_mut() = Some(path);
                        }
                        Err(e) => {
                            self.status.set_text(&e);
                            if e.len() > 140 {
                                nwg::modal_error_message(&self.window, "Download", &e);
                            }
                        }
                    }
                }
            }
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
            quality: self.quality.selection().unwrap_or(0),
            browser: self.browser.selection().unwrap_or(0),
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
