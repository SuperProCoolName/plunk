use native_windows_gui as nwg;
use plunk::Theme;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::{COLORREF, HWND, RECT},
        Graphics::{
            Dwm::{
                DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DwmSetWindowAttribute,
            },
            Gdi::*,
        },
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{
                DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, ODT_BUTTON,
            },
            Input::KeyboardAndMouse::GetFocus,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const fn rgb(hex: u32) -> COLORREF {
    ((hex & 0xFF0000) >> 16) | (hex & 0x00FF00) | ((hex & 0x0000FF) << 16)
}

const BACKGROUND: COLORREF = rgb(0x191B1F);
const FIELD: COLORREF = rgb(0x282B30);
const BUTTON: COLORREF = rgb(0x2F3237);
const BORDER: COLORREF = rgb(0x696F79);
const TEXT: COLORREF = rgb(0xF2F4F8);
const DISABLED_TEXT: COLORREF = rgb(0xA9B2C2);
const ACCENT: COLORREF = rgb(0x006BCC);
const ACCENT_PRESSED: COLORREF = rgb(0x0054A0);
const CAPTION_DEFAULT: COLORREF = 0xFFFF_FFFF;

struct Brush(HBRUSH);

impl Brush {
    fn new(color: COLORREF) -> Self {
        Self(unsafe { CreateSolidBrush(color) })
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}

struct Colors {
    dark: Cell<bool>,
    primary: HWND,
    inputs: Vec<HWND>,
    background: Brush,
    field: Brush,
    button: Brush,
    border: Brush,
    accent: Brush,
    accent_pressed: Brush,
}

pub struct Appearance {
    handler: nwg::RawEventHandler,
    combo_handlers: Vec<nwg::RawEventHandler>,
    colors: Rc<Colors>,
    window: HWND,
    theme: Rc<Cell<Theme>>,
}

impl Appearance {
    pub fn bind(
        window: &nwg::Window,
        primary: &nwg::Button,
        buttons: &[&nwg::Button],
        inputs: &[&nwg::TextInput],
        combos: &[&nwg::ComboBox<String>],
    ) -> Result<Self, nwg::NwgError> {
        let window_handle = window.handle.hwnd().unwrap().cast();
        let colors = Rc::new(Colors {
            dark: Cell::new(false),
            primary: primary.handle.hwnd().unwrap().cast(),
            inputs: inputs
                .iter()
                .map(|input| input.handle.hwnd().unwrap().cast())
                .collect(),
            background: Brush::new(BACKGROUND),
            field: Brush::new(FIELD),
            button: Brush::new(BUTTON),
            border: Brush::new(BORDER),
            accent: Brush::new(ACCENT),
            accent_pressed: Brush::new(ACCENT_PRESSED),
        });
        let theme = Rc::new(Cell::new(Theme::System));
        let current_colors = Rc::clone(&colors);
        let current_theme = Rc::clone(&theme);
        let handler =
            nwg::bind_raw_event_handler(&window.handle, 0x10001, move |hwnd, message, wp, lp| {
                if matches!(
                    message,
                    WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE
                ) {
                    apply(hwnd.cast(), current_theme.get(), &current_colors);
                }
                current_colors.paint(hwnd.cast(), message, wp, lp)
            })?;
        for button in buttons {
            let handle = button.handle.hwnd().unwrap().cast();
            unsafe {
                let style = GetWindowLongW(handle, GWL_STYLE);
                SetWindowLongW(handle, GWL_STYLE, (style & !BS_TYPEMASK) | BS_OWNERDRAW);
            }
        }
        let combo_handlers = combos
            .iter()
            .filter_map(|combo| {
                let colors = Rc::clone(&colors);
                nwg::bind_raw_event_handler(&combo.handle, 0x10001, move |hwnd, message, wp, lp| {
                    colors.paint_combo(hwnd.cast(), message, wp, lp)
                })
                .ok()
            })
            .collect();
        Ok(Self {
            handler,
            combo_handlers,
            colors,
            window: window_handle,
            theme,
        })
    }

    pub fn set(&self, theme: Theme) {
        self.theme.set(theme);
        apply(self.window, theme, &self.colors);
    }
}

impl Drop for Appearance {
    fn drop(&mut self) {
        for handler in &self.combo_handlers {
            let _ = nwg::unbind_raw_event_handler(handler);
        }
        let _ = nwg::unbind_raw_event_handler(&self.handler);
    }
}

fn system_dark() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    result == 0 && value == 0
}

fn high_contrast() -> bool {
    let mut settings = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            settings.cbSize,
            (&mut settings as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && settings.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

fn apply(window: HWND, theme: Theme, colors: &Colors) {
    let dark = !high_contrast()
        && match theme {
            Theme::System => system_dark(),
            Theme::Light => false,
            Theme::Dark => true,
        };
    let changed = colors.dark.replace(dark) != dark;
    if changed {
        let enabled = i32::from(dark);
        let caption = if dark { BACKGROUND } else { CAPTION_DEFAULT };
        let text = if dark { TEXT } else { CAPTION_DEFAULT };
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&enabled as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            DwmSetWindowAttribute(
                window,
                DWMWA_CAPTION_COLOR as u32,
                (&caption as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            );
            DwmSetWindowAttribute(
                window,
                DWMWA_TEXT_COLOR as u32,
                (&text as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            );
        }
    }
    unsafe {
        RedrawWindow(
            window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        )
    };
}

impl Colors {
    fn paint(&self, window: HWND, message: u32, wp: usize, lp: isize) -> Option<isize> {
        if message == WM_DRAWITEM && lp != 0 {
            // The structure is owned by Win32 and valid for this message.
            let item = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            if item.CtlType == ODT_BUTTON {
                self.draw_button(item);
                return Some(1);
            }
        }
        if !self.dark.get() {
            return None;
        }
        let dc = wp as HDC;
        match message {
            WM_ERASEBKGND => {
                let mut bounds = RECT::default();
                unsafe {
                    GetClientRect(window, &mut bounds);
                    FillRect(dc, &bounds, self.background.0);
                }
                Some(1)
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                let control = lp as HWND;
                let field = message != WM_CTLCOLORSTATIC || self.inputs.contains(&control);
                unsafe {
                    SetTextColor(
                        dc,
                        if GetWindowLongW(control, GWL_STYLE) as u32 & WS_DISABLED == 0 {
                            TEXT
                        } else {
                            DISABLED_TEXT
                        },
                    );
                    SetBkColor(dc, if field { FIELD } else { BACKGROUND });
                    SetBkMode(dc, if field { OPAQUE } else { TRANSPARENT } as i32);
                }
                Some(if field {
                    self.field.0
                } else {
                    self.background.0
                } as isize)
            }
            _ => None,
        }
    }

    fn paint_combo(&self, window: HWND, message: u32, wp: usize, lp: isize) -> Option<isize> {
        if !self.dark.get() {
            return None;
        }
        match message {
            WM_PAINT => unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                if !dc.is_null() {
                    self.draw_combo(window, dc);
                    EndPaint(window, &paint);
                }
                Some(0)
            },
            WM_PRINTCLIENT => {
                self.draw_combo(window, wp as HDC);
                Some(0)
            }
            WM_CTLCOLORLISTBOX => self.paint(window, message, wp, lp),
            WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | CB_SETCURSEL | WM_KEYDOWN | WM_LBUTTONUP => {
                unsafe { InvalidateRect(window, null(), 0) };
                None
            }
            _ => None,
        }
    }

    fn draw_combo(&self, window: HWND, dc: HDC) {
        unsafe {
            let saved = SaveDC(dc);
            let mut bounds = RECT::default();
            GetClientRect(window, &mut bounds);
            FillRect(dc, &bounds, self.field.0);
            FrameRect(dc, &bounds, self.border.0);
            let enabled = GetWindowLongW(window, GWL_STYLE) as u32 & WS_DISABLED == 0;
            let color = if enabled { TEXT } else { DISABLED_TEXT };
            SetTextColor(dc, color);
            SetBkMode(dc, TRANSPARENT as i32);
            let font = SendMessageW(window, WM_GETFONT, 0, 0) as HGDIOBJ;
            if !font.is_null() {
                SelectObject(dc, font);
            }

            // Scale the inset and chevron with the native selection field.
            let midpoint = bounds.bottom / 2;
            let arrow_x = bounds.right - midpoint;
            let arrow_half = (midpoint / 3).max(3);
            let pen = CreatePen(PS_SOLID, 1, color);
            if !pen.is_null() {
                let old_pen = SelectObject(dc, pen);
                MoveToEx(
                    dc,
                    arrow_x - arrow_half,
                    midpoint - arrow_half / 2,
                    null_mut(),
                );
                LineTo(dc, arrow_x, midpoint + arrow_half / 2);
                LineTo(dc, arrow_x + arrow_half, midpoint - arrow_half / 2);
                SelectObject(dc, old_pen);
                DeleteObject(pen);
            }

            let selected = SendMessageW(window, CB_GETCURSEL, 0, 0);
            if selected >= 0 {
                let len = SendMessageW(window, CB_GETLBTEXTLEN, selected as usize, 0);
                if len > 0 {
                    let mut label = vec![0u16; len as usize + 1];
                    let count = SendMessageW(
                        window,
                        CB_GETLBTEXT,
                        selected as usize,
                        label.as_mut_ptr() as isize,
                    );
                    if count > 0 {
                        let mut text = RECT {
                            left: midpoint / 2,
                            right: arrow_x - arrow_half - 5,
                            ..bounds
                        };
                        DrawTextW(
                            dc,
                            label.as_ptr(),
                            count as i32,
                            &mut text,
                            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                        );
                    }
                }
            }
            if GetFocus() == window
                && SendMessageW(window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
            {
                InflateRect(&mut bounds, -4, -4);
                DrawFocusRect(dc, &bounds);
            }
            RestoreDC(dc, saved);
        }
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let pressed = item.itemState & ODS_SELECTED != 0;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let focused = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
        let dc = item.hDC;
        let mut bounds = item.rcItem;
        let old = unsafe { SaveDC(dc) };
        unsafe {
            if self.dark.get() {
                let brush = if item.hwndItem == self.primary && !disabled {
                    if pressed {
                        self.accent_pressed.0
                    } else {
                        self.accent.0
                    }
                } else if pressed {
                    self.field.0
                } else {
                    self.button.0
                };
                FillRect(dc, &bounds, brush);
                FrameRect(dc, &bounds, self.border.0);
                SetTextColor(dc, if disabled { DISABLED_TEXT } else { TEXT });
            } else {
                let state = DFCS_BUTTONPUSH
                    | if pressed { DFCS_PUSHED } else { 0 }
                    | if disabled { DFCS_INACTIVE } else { 0 };
                DrawFrameControl(dc, &mut bounds, DFC_BUTTON, state);
                SetTextColor(
                    dc,
                    GetSysColor(if disabled {
                        COLOR_GRAYTEXT
                    } else {
                        COLOR_BTNTEXT
                    }),
                );
            }
            let count = GetWindowTextLengthW(item.hwndItem);
            let mut label = vec![0u16; count as usize + 1];
            let length = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), count + 1);
            SetBkMode(dc, TRANSPARENT as i32);
            DrawTextW(
                dc,
                label.as_ptr(),
                length,
                &mut bounds,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
            );
            if focused {
                InflateRect(&mut bounds, -4, -4);
                DrawFocusRect(dc, &bounds);
            }
            RestoreDC(dc, old);
        }
    }
}
