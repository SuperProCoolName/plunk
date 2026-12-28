use native_windows_gui as nwg;
use plunk::Theme;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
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
                WM_MOUSELEAVE,
            },
            Input::KeyboardAndMouse::{GetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const fn rgb(hex: u32) -> COLORREF {
    ((hex & 0xFF0000) >> 16) | (hex & 0x00FF00) | ((hex & 0x0000FF) << 16)
}

const CAPTION_DEFAULT: COLORREF = 0xFFFF_FFFF;

struct Palette {
    background: Brush,
    field: Brush,
    field_color: COLORREF,
    border: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    on_accent: COLORREF,
    accent: COLORREF,
    accent_hover: COLORREF,
    accent_pressed: COLORREF,
    secondary: COLORREF,
    secondary_hover: COLORREF,
    secondary_pressed: COLORREF,
    secondary_text: COLORREF,
    caption: COLORREF,
    focus: COLORREF,
}

impl Palette {
    fn new(dark: bool) -> Self {
        let field_color = rgb(if dark { 0x131B27 } else { 0xFFFFFF });
        Self {
            background: Brush::new(rgb(if dark { 0x1A2230 } else { 0xFBFCFF })),
            field: Brush::new(field_color),
            field_color,
            border: rgb(if dark { 0x6A7C97 } else { 0x828EA3 }),
            text: rgb(if dark { 0xEDF2FB } else { 0x172032 }),
            muted: rgb(if dark { 0xAEBBD0 } else { 0x4C586C }),
            on_accent: rgb(if dark { 0x111D33 } else { 0xFFFFFF }),
            accent: rgb(if dark { 0x7BA5F7 } else { 0x2656CB }),
            accent_hover: rgb(if dark { 0x91B5FE } else { 0x1D46B3 }),
            accent_pressed: rgb(if dark { 0x6994EA } else { 0x193B96 }),
            secondary: rgb(if dark { 0x263650 } else { 0xE8EEFC }),
            secondary_hover: rgb(if dark { 0x304568 } else { 0xDCE7FE }),
            secondary_pressed: rgb(if dark { 0x374D70 } else { 0xCFDDF9 }),
            secondary_text: rgb(if dark { 0xB9CDFF } else { 0x2248A2 }),
            caption: rgb(if dark { 0x202B3D } else { 0xF3F6FB }),
            focus: rgb(if dark { 0x91B5FE } else { 0x2248A2 }),
        }
    }
}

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
    mode: Cell<Mode>,
    hot: Cell<HWND>,
    primary: HWND,
    trim: HWND,
    quiet_buttons: Vec<HWND>,
    inputs: Vec<HWND>,
    light: Palette,
    dark: Palette,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Light,
    Dark,
    HighContrast,
}

pub struct Appearance {
    handler: nwg::RawEventHandler,
    control_handlers: Vec<nwg::RawEventHandler>,
    colors: Rc<Colors>,
    window: HWND,
    theme: Rc<Cell<Theme>>,
}

impl Appearance {
    pub fn bind(
        window: &nwg::Window,
        primary: &nwg::Button,
        trim: &nwg::Button,
        quiet_buttons: &[&nwg::Button],
        buttons: &[&nwg::Button],
        inputs: &[&nwg::TextInput],
        combos: &[(&nwg::ComboBox<String>, i32)],
    ) -> Result<Self, nwg::NwgError> {
        let window_handle = window.handle.hwnd().unwrap().cast();
        let colors = Rc::new(Colors {
            mode: Cell::new(Mode::HighContrast),
            hot: Cell::new(null_mut()),
            primary: primary.handle.hwnd().unwrap().cast(),
            trim: trim.handle.hwnd().unwrap().cast(),
            quiet_buttons: quiet_buttons
                .iter()
                .map(|b| b.handle.hwnd().unwrap().cast())
                .collect(),
            inputs: inputs
                .iter()
                .map(|input| input.handle.hwnd().unwrap().cast())
                .collect(),
            light: Palette::new(false),
            dark: Palette::new(true),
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
        let mut control_handlers = Vec::new();
        for button in buttons
            .iter()
            .copied()
            .chain([primary, trim])
            .chain(quiet_buttons.iter().copied())
        {
            let handle = button.handle.hwnd().unwrap().cast();
            unsafe {
                let style = GetWindowLongW(handle, GWL_STYLE);
                SetWindowLongW(handle, GWL_STYLE, (style & !BS_TYPEMASK) | BS_OWNERDRAW);
            }
            let colors = Rc::clone(&colors);
            if let Ok(handler) =
                nwg::bind_raw_event_handler(&button.handle, 0x10002, move |hwnd, message, _, _| {
                    colors.track_button(hwnd.cast(), message);
                    None
                })
            {
                control_handlers.push(handler);
            }
        }
        for &(combo, height) in combos {
            let window = combo.handle.hwnd().unwrap().cast();
            unsafe {
                // CBS_DROPDOWNLIST picks its own collapsed height from the font.
                let field = SendMessageW(window, CB_GETITEMHEIGHT, usize::MAX, 0);
                let mut bounds = RECT::default();
                GetClientRect(window, &mut bounds);
                let dc = GetDC(window);
                if field > 0 && !dc.is_null() {
                    let insets = (bounds.bottom - field as i32).max(0);
                    let height = (px(dc, height) - insets).max(field as i32);
                    SendMessageW(window, CB_SETITEMHEIGHT, usize::MAX, height as isize);
                }
                if !dc.is_null() {
                    ReleaseDC(window, dc);
                }
            }
            let colors = Rc::clone(&colors);
            if let Ok(handler) =
                nwg::bind_raw_event_handler(&combo.handle, 0x10002, move |hwnd, message, wp, lp| {
                    colors.paint_combo(hwnd.cast(), message, wp, lp)
                })
            {
                control_handlers.push(handler);
            }
        }
        for input in inputs {
            let colors = Rc::clone(&colors);
            if let Ok(handler) =
                nwg::bind_raw_event_handler(&input.handle, 0x10002, move |hwnd, message, _, lp| {
                    colors.paint_input(hwnd.cast(), message, lp)
                })
            {
                control_handlers.push(handler);
            }
        }
        Ok(Self {
            handler,
            control_handlers,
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
        for handler in &self.control_handlers {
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
    let mode = if high_contrast() {
        Mode::HighContrast
    } else if match theme {
        Theme::System => system_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    } {
        Mode::Dark
    } else {
        Mode::Light
    };
    let previous = colors.mode.replace(mode);
    if previous != mode {
        let enabled = i32::from(mode == Mode::Dark);
        let caption = colors.palette().map_or(CAPTION_DEFAULT, |p| p.caption);
        let text = colors.palette().map_or(CAPTION_DEFAULT, |p| p.text);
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
        if previous == Mode::HighContrast || mode == Mode::HighContrast {
            for &input in &colors.inputs {
                unsafe {
                    SetWindowPos(
                        input,
                        null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    }
    unsafe {
        RedrawWindow(
            window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        )
    };
}

impl Colors {
    fn palette(&self) -> Option<&Palette> {
        match self.mode.get() {
            Mode::Light => Some(&self.light),
            Mode::Dark => Some(&self.dark),
            Mode::HighContrast => None,
        }
    }

    fn track_button(&self, window: HWND, message: u32) {
        match message {
            WM_MOUSEMOVE if self.hot.get() != window => unsafe {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tracking) != 0 {
                    let old = self.hot.replace(window);
                    if !old.is_null() {
                        InvalidateRect(old, null(), 0);
                    }
                    InvalidateRect(window, null(), 0);
                }
            },
            WM_MOUSELEAVE | WM_SHOWWINDOW | WM_ENABLE if self.hot.get() == window => {
                self.hot.set(null_mut());
                unsafe { InvalidateRect(window, null(), 0) };
            }
            _ => {}
        }
    }

    fn paint(&self, window: HWND, message: u32, wp: usize, lp: isize) -> Option<isize> {
        if message == WM_DRAWITEM && lp != 0 {
            // The structure is owned by Win32 and valid for this message.
            let item = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            if item.CtlType == ODT_BUTTON {
                self.draw_button(item);
                return Some(1);
            }
        }
        let palette = self.palette()?;
        let dc = wp as HDC;
        match message {
            WM_ERASEBKGND => {
                let mut bounds = RECT::default();
                unsafe {
                    GetClientRect(window, &mut bounds);
                    FillRect(dc, &bounds, palette.background.0);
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
                            palette.text
                        } else {
                            palette.muted
                        },
                    );
                    if field {
                        SetBkColor(dc, palette.field_color);
                    }
                    SetBkMode(dc, if field { OPAQUE } else { TRANSPARENT } as i32);
                }
                Some(if field {
                    palette.field.0
                } else {
                    palette.background.0
                } as isize)
            }
            _ => None,
        }
    }

    fn paint_combo(&self, window: HWND, message: u32, wp: usize, lp: isize) -> Option<isize> {
        let palette = self.palette()?;
        match message {
            WM_PAINT => unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                if !dc.is_null() {
                    Self::draw_combo(palette, window, dc);
                    EndPaint(window, &paint);
                }
                Some(0)
            },
            WM_PRINTCLIENT => {
                Self::draw_combo(palette, window, wp as HDC);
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

    fn draw_combo(palette: &Palette, window: HWND, dc: HDC) {
        unsafe {
            let saved = SaveDC(dc);
            let mut bounds = RECT::default();
            GetClientRect(window, &mut bounds);
            FillRect(dc, &bounds, palette.background.0);
            let enabled = GetWindowLongW(window, GWL_STYLE) as u32 & WS_DISABLED == 0;
            let color = if enabled { palette.text } else { palette.muted };
            let focused = GetFocus() == window
                && SendMessageW(window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0;
            rounded(
                dc,
                &bounds,
                palette.field_color,
                Some(if focused {
                    palette.focus
                } else {
                    palette.border
                }),
            );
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
            RestoreDC(dc, saved);
        }
    }

    fn paint_input(&self, window: HWND, message: u32, lp: isize) -> Option<isize> {
        let palette = self.palette()?;
        match message {
            WM_NCCALCSIZE if lp != 0 => unsafe {
                // Both forms of WM_NCCALCSIZE begin with the proposed rectangle.
                let area = &mut *(lp as *mut RECT);
                let dc = GetDC(window);
                if dc.is_null() {
                    return None;
                }
                let saved = SaveDC(dc);
                select_font(window, dc);
                let mut metrics = TEXTMETRICW::default();
                let measured = GetTextMetricsW(dc, &mut metrics) != 0;
                let horizontal = px(dc, 10).min((area.right - area.left - 1).max(0) / 2);
                RestoreDC(dc, saved);
                ReleaseDC(window, dc);
                if !measured {
                    return None;
                }
                let vertical = ((area.bottom - area.top - metrics.tmHeight) / 2).max(0);
                InflateRect(area, -horizontal, -vertical);
                Some(0)
            },
            WM_NCPAINT => unsafe {
                let dc = GetWindowDC(window);
                if dc.is_null() {
                    return None;
                }
                let mut bounds = RECT::default();
                let mut client = RECT::default();
                let mut origin = POINT::default();
                GetWindowRect(window, &mut bounds);
                GetClientRect(window, &mut client);
                ClientToScreen(window, &mut origin);
                OffsetRect(&mut client, origin.x - bounds.left, origin.y - bounds.top);
                OffsetRect(&mut bounds, -bounds.left, -bounds.top);
                ExcludeClipRect(dc, client.left, client.top, client.right, client.bottom);
                FillRect(dc, &bounds, palette.background.0);
                let edge = if GetFocus() == window {
                    palette.focus
                } else {
                    palette.border
                };
                rounded(dc, &bounds, palette.field_color, Some(edge));
                ReleaseDC(window, dc);
                Some(0)
            },
            WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE => {
                unsafe { RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME) };
                None
            }
            _ => None,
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
            let window = item.hwndItem;
            let primary = window == self.primary;
            let trim = window == self.trim;
            let palette = self.palette();
            if let Some(p) = palette {
                let quiet = trim || self.quiet_buttons.contains(&window);
                let hot = self.hot.get() == window && !disabled;
                let fill = match (disabled, primary, pressed, hot, quiet) {
                    (true, _, _, _, _) => Some(p.secondary),
                    (_, true, true, _, _) => Some(p.accent_pressed),
                    (_, true, _, true, _) => Some(p.accent_hover),
                    (_, true, _, _, _) => Some(p.accent),
                    (_, _, true, _, _) => Some(p.secondary_pressed),
                    (_, _, _, true, _) => Some(p.secondary_hover),
                    (_, _, _, _, false) => Some(p.secondary),
                    _ => None,
                };
                let ink = if disabled {
                    p.muted
                } else if primary {
                    p.on_accent
                } else if quiet && !trim {
                    p.muted
                } else {
                    p.secondary_text
                };
                FillRect(dc, &bounds, p.background.0);
                if let Some(fill) = fill {
                    rounded(dc, &bounds, fill, None);
                }
                SetTextColor(dc, ink);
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
            select_font(window, dc);
            let count = GetWindowTextLengthW(window);
            let mut label = vec![0u16; count as usize + 1];
            let length = GetWindowTextW(window, label.as_mut_ptr(), count + 1);
            SetBkMode(dc, TRANSPARENT as i32);
            let mut text = bounds;
            let download = primary
                && palette.is_some()
                && label[..length as usize]
                    .iter()
                    .copied()
                    .eq("Download".encode_utf16());
            let alignment = if trim && palette.is_some() {
                text.left += px(dc, 4);
                DT_LEFT
            } else if download {
                let mut size = SIZE::default();
                GetTextExtentPoint32W(dc, label.as_ptr(), length, &mut size);
                let gap = px(dc, 22);
                let left = bounds.left + (bounds.right - bounds.left - size.cx - gap) / 2;
                draw_download_icon(dc, left, (bounds.top + bounds.bottom) / 2);
                text.left = left + gap;
                DT_LEFT
            } else {
                DT_CENTER
            };
            DrawTextW(
                dc,
                label.as_ptr(),
                length,
                &mut text,
                DT_SINGLELINE | alignment | DT_VCENTER | DT_NOPREFIX,
            );
            if focused {
                InflateRect(&mut bounds, -4, -4);
                DrawFocusRect(dc, &bounds);
            }
            RestoreDC(dc, old);
        }
    }
}

unsafe fn select_font(window: HWND, dc: HDC) {
    unsafe {
        let font = SendMessageW(window, WM_GETFONT, 0, 0) as HGDIOBJ;
        if !font.is_null() {
            SelectObject(dc, font);
        }
    }
}

fn px(dc: HDC, logical: i32) -> i32 {
    let dpi = unsafe { GetDeviceCaps(dc, LOGPIXELSX as i32) };
    (logical * dpi.max(96) + 48) / 96
}

unsafe fn rounded(dc: HDC, area: &RECT, fill: COLORREF, edge: Option<COLORREF>) {
    let brush = Brush::new(fill);
    unsafe {
        let pen = edge.map(|color| CreatePen(PS_SOLID, 1, color));
        let saved = SaveDC(dc);
        SelectObject(dc, brush.0);
        SelectObject(dc, pen.unwrap_or_else(|| GetStockObject(NULL_PEN)));
        let diameter = px(dc, 16);
        RoundRect(
            dc,
            area.left,
            area.top,
            area.right,
            area.bottom,
            diameter,
            diameter,
        );
        RestoreDC(dc, saved);
        if let Some(pen) = pen {
            DeleteObject(pen);
        }
    }
}

unsafe fn draw_download_icon(dc: HDC, left: i32, middle: i32) {
    let s = |n| px(dc, n);
    unsafe {
        let pen = CreatePen(PS_SOLID, s(1), GetTextColor(dc));
        if pen.is_null() {
            return;
        }
        let old = SelectObject(dc, pen);
        MoveToEx(dc, left + s(6), middle - s(7), null_mut());
        LineTo(dc, left + s(6), middle + s(3));
        MoveToEx(dc, left + s(2), middle - s(1), null_mut());
        LineTo(dc, left + s(6), middle + s(3));
        LineTo(dc, left + s(11), middle - s(2));
        MoveToEx(dc, left, middle + s(6), null_mut());
        LineTo(dc, left + s(13), middle + s(6));
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
