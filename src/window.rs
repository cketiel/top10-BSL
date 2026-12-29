//! Widget window: borderless, off the taskbar and always below the others.

use std::cell::RefCell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::model::Snapshot;
use crate::render::{self, Hit, Renderer, View};
use crate::{autostart, sources, store};

const WM_FETCH_DONE: u32 = WM_APP + 1;
/// Requests a redraw: the layered window does not receive WM_PAINT when invalidated.
const WM_REDRAW: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_ID: usize = 1;
const REATTACH_TIMER_ID: usize = 2;
/// How often to check whether a download is due (also covers waking up from sleep).
const TIMER_MS: u32 = 15 * 60 * 1000;
const REFRESH_EVERY: u64 = 12 * 60 * 60;
const RETRY_AFTER_ERROR: u64 = 30 * 60;
/// Minimum time between two manual refreshes, to avoid loading the BSL.
const MANUAL_COOLDOWN: u64 = 30;

const MENU_REFRESH: usize = 1;
const MENU_AUTOSTART: usize = 2;
const MENU_EXIT: usize = 3;

struct FetchDone {
    result: std::result::Result<Snapshot, String>,
}

struct App {
    hwnd: HWND,
    state: store::State,
    renderer: Renderer,
    dpi: u32,
    fetching: bool,
    error: Option<String>,
    last_manual: u64,
    /// Button under the mouse (for the highlight and the tooltip).
    hover: Option<Hit>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// UTC time (HH:MM) of a Unix instant, in the same time zone as the BSL time.
fn utc_time(unix: u64) -> String {
    format!("{:02}:{:02}", unix / 3600 % 24, unix / 60 % 60)
}

fn scale(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).round() as i32
}

fn lparam_point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 }
}

impl App {
    fn to_dip(&self, x: i32, y: i32) -> (f32, f32) {
        let k = 96.0 / self.dpi as f32;
        (x as f32 * k, y as f32 * k)
    }

    fn hit_at_screen(&self, mut pt: POINT) -> Hit {
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let (x, y) = self.to_dip(pt.x, pt.y);
        render::hit_test(x, y)
    }

    /// Opens an address in the default browser.
    fn open_url(&mut self, url: &str) {
        self.hover = None;
        self.invalidate();
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_REDRAW, WPARAM(0), LPARAM(0));
        }
    }

    fn start_fetch(&mut self) {
        if self.fetching {
            return;
        }
        self.fetching = true;
        self.invalidate();
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let result = sources::fetch().inspect(store::download_flags);
            let done = Box::into_raw(Box::new(FetchDone { result }));
            unsafe {
                if PostMessageW(Some(HWND(hwnd as _)), WM_FETCH_DONE, WPARAM(0), LPARAM(done as isize)).is_err() {
                    drop(Box::from_raw(done));
                }
            }
        });
    }

    fn manual_refresh(&mut self) {
        let now = store::now();
        if now.saturating_sub(self.last_manual) >= MANUAL_COOLDOWN {
            self.last_manual = now;
            self.start_fetch();
        }
    }

    fn fetch_done(&mut self, done: FetchDone) {
        self.fetching = false;
        match done.result {
            Ok(snapshot) => {
                self.state.snapshot = Some(snapshot);
                self.state.last_check = store::now();
                self.state.next_fetch = self.state.last_check + REFRESH_EVERY;
                self.error = None;
                self.renderer.forget_missing_images();
            }
            Err(e) => {
                self.state.next_fetch = store::now() + RETRY_AFTER_ERROR;
                self.error = Some(e);
            }
        }
        store::save(&self.state);
        self.invalidate();
    }

    fn paint(&mut self) {
        let region = self.state.region;
        let race = self.state.race;
        let title = format!("BSL · {}", region.label());
        let (subtitle, alert) = match (&self.state.snapshot, &self.error) {
            (Some(s), None) if self.state.last_check > 0 => {
                (format!("{} · checked {}", s.updated, utc_time(self.state.last_check)), false)
            }
            (Some(s), None) => (s.updated.clone(), false),
            (Some(s), Some(_)) => (format!("Offline · {}", s.updated), true),
            (None, Some(e)) => (format!("Error: {e}"), true),
            (None, None) => ("Loading…".to_string(), false),
        };
        let players = self.state.snapshot.as_ref().map_or_else(Vec::new, |s| s.top(region, race));
        let refresh_tip = if self.fetching {
            "Updating…"
        } else if store::now().saturating_sub(self.last_manual) < MANUAL_COOLDOWN {
            "Just refreshed"
        } else {
            "Refresh now"
        };
        let view = View {
            title,
            subtitle,
            alert,
            busy: self.fetching,
            region,
            race,
            players: &players,
            hover: self.hover,
            refresh_tip,
        };
        self.renderer.draw(self.hwnd, &view);
        unsafe {
            let _ = ValidateRect(Some(self.hwnd), None);
        }
    }

    fn save_position(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut rc);
        }
        self.state.x = Some(rc.left);
        self.state.y = Some(rc.top);
        store::save(&self.state);
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_PAINT | WM_REDRAW => self.paint(),
            WM_SIZE => {
                let (w, h) = ((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
                self.renderer.resize(w, h);
            }
            WM_NCHITTEST => {
                // The buttons are "client"; the rest drags the window.
                let hit = match self.hit_at_screen(lparam_point(lparam)) {
                    Hit::Body => HTCAPTION,
                    _ => HTCLIENT,
                };
                return Some(LRESULT(hit as isize));
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                // Hand over the buttons; move arrow elsewhere, which drags the widget.
                let shape = match self.hit_at_screen(pt) {
                    Hit::Body => IDC_SIZEALL,
                    _ => IDC_HAND,
                };
                unsafe {
                    if let Ok(cursor) = LoadCursorW(None, shape) {
                        SetCursor(Some(cursor));
                    }
                }
                return Some(LRESULT(1));
            }
            WM_LBUTTONDOWN => {
                let pt = lparam_point(lparam);
                let (x, y) = self.to_dip(pt.x, pt.y);
                match render::hit_test(x, y) {
                    Hit::Refresh => self.manual_refresh(),
                    // DestroyWindow reenters wndproc: close with a message so that APP is not borrowed.
                    Hit::Close => unsafe {
                        let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    },
                    Hit::Region(region) if region != self.state.region => {
                        self.state.region = region;
                        self.invalidate();
                    }
                    Hit::Github => self.open_url(render::GITHUB_URL),
                    Hit::Link => self.open_url(render::RANKING_URL),
                    Hit::Race(race) if race != self.state.race => {
                        self.state.race = race;
                        self.invalidate();
                    }
                    _ => {}
                }
            }
            WM_MOUSEMOVE => {
                let pt = lparam_point(lparam);
                let (x, y) = self.to_dip(pt.x, pt.y);
                let hover = match render::hit_test(x, y) {
                    h @ (Hit::Refresh | Hit::Close | Hit::Github | Hit::Link) => Some(h),
                    _ => None,
                };
                if hover != self.hover {
                    self.hover = hover;
                    self.invalidate();
                }
                // Notifies with WM_MOUSELEAVE when the mouse leaves the button area.
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
            WM_MOUSELEAVE | WM_NCMOUSEMOVE if self.hover.is_some() => {
                self.hover = None;
                self.invalidate();
            }
            WM_EXITSIZEMOVE => self.save_position(),
            WM_DPICHANGED => {
                self.dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
                self.renderer.set_dpi(self.dpi as f32);
                let suggested = unsafe { &*(lparam.0 as *const RECT) };
                let (w, h) = (scale(render::WIDTH, self.dpi), scale(render::HEIGHT, self.dpi));
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        w,
                        h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                // WM_SIZE arrives while APP is borrowed and gets lost: resize here.
                self.renderer.resize(w as u32, h as u32);
                self.invalidate();
            }
            WM_TIMER if wparam.0 == REATTACH_TIMER_ID => unsafe {
                let _ = KillTimer(Some(self.hwnd), REATTACH_TIMER_ID);
                send_to_back(self.hwnd);
            },
            WM_TIMER if wparam.0 == TIMER_ID => {
                if store::now() >= self.state.next_fetch {
                    self.start_fetch();
                }
            }
            WM_FETCH_DONE => {
                let done = unsafe { Box::from_raw(lparam.0 as *mut FetchDone) };
                self.fetch_done(*done);
            }
            WM_DESTROY => {
                self.save_position();
                unsafe { PostQuitMessage(0) };
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

/// The menu opens its own message loop: it is shown without APP borrowed.
fn show_menu(hwnd: HWND, lparam: LPARAM) {
    let mut pt = lparam_point(lparam);
    if lparam.0 == -1 {
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
    }
    let command = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let autostart_flag = if autostart::is_enabled() { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, MENU_REFRESH, w!("Refresh now"));
        let _ = AppendMenuW(menu, MF_STRING | autostart_flag, MENU_AUTOSTART, w!("Start with Windows"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Exit"));
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        command.0 as usize
    };
    match command {
        MENU_REFRESH => {
            with_app(|app| app.manual_refresh());
        }
        MENU_AUTOSTART => autostart::set(!autostart::is_enabled()),
        MENU_EXIT => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        _ => {}
    }
}

/// Win+D ("Show desktop") minimizes normal windows, but not those owned by the desktop: this is
/// what Rainmeter and the old gadgets do.
fn attach_to_desktop(hwnd: HWND) {
    extern "system" fn find_icons_host(candidate: HWND, found: LPARAM) -> windows::core::BOOL {
        unsafe {
            if FindWindowExW(Some(candidate), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
                *(found.0 as *mut HWND) = candidate;
                return false.into();
            }
        }
        true.into()
    }
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) else { return };
        let mut owner = progman;
        // Before Windows 11 24H2 the icons (SHELLDLL_DefView) may live in a separate WorkerW.
        if FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_err() {
            let mut found = HWND::default();
            let _ = EnumWindows(Some(find_icons_host), LPARAM(&mut found as *mut HWND as isize));
            if !found.is_invalid() {
                owner = found;
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner.0 as isize);
    }
}

/// Widget window, for the foreground change notification (which receives no parameters of its own).
static WIDGET: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// On Windows 11 23H2, Win+D moves the desktop icons from `Progman` to a `WorkerW` and brings it to
/// the front, covering the widget. Every time the foreground window changes, the widget is attached
/// again to whoever has the icons and, if the desktop came to the foreground, placed above it.
extern "system" fn on_foreground(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    foreground: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let widget = HWND(WIDGET.load(std::sync::atomic::Ordering::Relaxed) as _);
    if widget.is_invalid() {
        return;
    }
    attach_to_desktop(widget);
    let mut class = [0u16; 32];
    let len = unsafe { GetClassNameW(foreground, &mut class) } as usize;
    let class = String::from_utf16_lossy(&class[..len]);
    unsafe {
        if class == "WorkerW" || class == "Progman" {
            let _ = SetWindowPos(widget, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            // When going back to an application, Windows returns the icons to Progman a moment later:
            // wait a little to attach it again and send it to the back, behind the applications.
            SetTimer(Some(widget), REATTACH_TIMER_ID, 400, None);
        }
    }
}

fn send_to_back(hwnd: HWND) {
    attach_to_desktop(hwnd);
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

fn watch_desktop(hwnd: HWND) {
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    WIDGET.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
}

/// Message that Explorer broadcasts when it restarts: the widget must be attached to the desktop again.
fn taskbar_created() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == taskbar_created() {
        attach_to_desktop(hwnd);
        return LRESULT(0);
    }
    match msg {
        // HWND_BOTTOM is not forced: being owned by the desktop, the system already keeps it right above it
        // (below the applications). Forcing it to the bottom hid it behind the desktop with Win+D.
        WM_CONTEXTMENU => {
            show_menu(hwnd, lparam);
            return LRESULT(0);
        }
        _ => {}
    }
    if let Some(Some(result)) = with_app(|app| app.handle(msg, wparam, lparam)) {
        return result;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn initial_position(state: &store::State, width: i32) -> (i32, i32) {
    if let (Some(x), Some(y)) = (state.x, state.y) {
        let visible = unsafe { !MonitorFromPoint(POINT { x: x + 20, y: y + 10 }, MONITOR_DEFAULTTONULL).is_invalid() };
        if visible {
            return (x, y);
        }
    }
    let mut work = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut RECT as *mut _), Default::default());
    }
    (work.right - width - 24, work.top + 24)
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let instance = GetModuleHandleW(None)?;
        let class = w!("BslTop10Widget");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let state = store::load();
        let (x, y) = initial_position(&state, scale(render::WIDTH, 96));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class,
            &HSTRING::from("BSL Top 10"),
            WS_POPUP,
            x,
            y,
            scale(render::WIDTH, 96),
            scale(render::HEIGHT, 96),
            None,
            None,
            Some(instance.into()),
            None,
        )?;

        // Real size according to the DPI of the monitor where the window ended up.
        let dpi = GetDpiForWindow(hwnd).max(96);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            scale(render::WIDTH, dpi),
            scale(render::HEIGHT, dpi),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        attach_to_desktop(hwnd);
        watch_desktop(hwnd);
        // Without the rounded corners of Windows: the shape comes from the frame.
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );

        let renderer = Renderer::new(dpi as f32)?;
        let needs_fetch = state.snapshot.as_ref().is_none_or(|s| !s.full) || store::now() >= state.next_fetch;
        APP.with(|cell| {
            *cell.borrow_mut() = Some(App {
                hwnd,
                state,
                renderer,
                dpi,
                fetching: false,
                error: None,
                last_manual: 0,
                hover: None,
            })
        });

        SetTimer(Some(hwnd), TIMER_ID, TIMER_MS, None);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        send_to_back(hwnd);
        // A layered window does not receive WM_PAINT: without this first drawing it stayed invisible
        // when no download was due at startup.
        with_app(|app| app.invalidate());
        if needs_fetch {
            with_app(|app| app.start_fetch());
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
