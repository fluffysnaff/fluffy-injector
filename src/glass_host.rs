//! Native Windows 11 DirectComposition frameless host for `taut::Ui` + `taut::Surface`.
//!
//! Runs `InjectorApp` directly on a `WS_EX_NOREDIRECTIONBITMAP` Win32 window backed by
//! `GlassCompositor` (WinRT `HostBackdropBrush` live GPU Gaussian blur + premultiplied D3D11
//! `IDXGISwapChain1`), preserving frameless drag/resize, Windows 11 Snap Layouts, DPI scaling,
//! native clipboard, `.dll` file picker, drag-and-drop, and close save-hold semantics.

use crate::app::InjectorApp;
use crate::window_material::{GlassCompositor, GlassSpec};
use fluffy_ui::{DEFAULT_WINDOW_SIZE, MIN_WINDOW_SIZE};
use std::ffi::{c_void, OsStr, OsString};
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;
use taut::geom::{pt, Size};
use taut::{Button, Clipboard, Cursor, Event, HitTest, Key, Mods, Surface, Ui, WindowPlacement};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ScreenToClient, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F12, VK_HOME, VK_LEFT, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, IsIconic, IsZoomed, KillTimer, LoadCursorW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassW, SetCursor, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, CS_DBLCLKS, CW_USEDEFAULT, GWLP_USERDATA,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT,
    HTTOP, HTTOPLEFT, HTTOPRIGHT, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZENS, IDC_SIZEWE,
    MINMAXINFO, MSG, NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, WM_APP, WM_CHAR,
    WM_CLOSE, WM_DPICHANGED, WM_DROPFILES, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_THEMECHANGED,
    WM_TIMER, WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};

const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_WAKE: usize = 1;
const CF_UNICODETEXT: u32 = 13;

static HOST_HWND: AtomicIsize = AtomicIsize::new(0);

/// Wakes the active UI loop from any background thread (glass host or `taut::run` fallback).
pub(crate) fn wake() {
    let raw = HOST_HWND.load(Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(raw as *mut c_void)), WM_APP_WAKE, WPARAM(0), LPARAM(0));
        }
    } else {
        taut::Waker.wake();
    }
}

/// Native Win32 `.dll` file picker anchored to the live window.
pub(crate) fn pick_dll_file(owner_raw: Option<isize>, folder: &Path) -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 32_768];
    let filter: Vec<u16> = "DLL files (*.dll)\0*.dll\0All files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select DLL to stage\0".encode_utf16().collect();
    let initial_dir: Option<Vec<u16>> = folder
        .is_dir()
        .then(|| OsStr::new(folder).encode_wide().chain(Some(0)).collect());

    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner_raw
            .map(|h| HWND(h as *mut c_void))
            .unwrap_or_default(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrInitialDir: initial_dir
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        let len = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        if len > 0 {
            return Some(PathBuf::from(OsString::from_wide(&file_buf[..len])));
        }
    }
    None
}

struct WinClipboard;

impl Clipboard for WinClipboard {
    fn get(&mut self) -> Option<String> {
        unsafe {
            if OpenClipboard(None).is_err() {
                return None;
            }
            let result = GetClipboardData(CF_UNICODETEXT).ok().and_then(|handle| {
                let hglobal = HGLOBAL(handle.0);
                let ptr = GlobalLock(hglobal) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                let _ = GlobalUnlock(hglobal);
                Some(s)
            });
            let _ = CloseClipboard();
            result
        }
    }

    fn set(&mut self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let bytes = wide.len() * size_of::<u16>();
        unsafe {
            if OpenClipboard(None).is_err() {
                return;
            }
            let _ = EmptyClipboard();
            if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
                let ptr = GlobalLock(mem) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                    let _ = GlobalUnlock(mem);
                    if SetClipboardData(
                        CF_UNICODETEXT,
                        Some(windows::Win32::Foundation::HANDLE(mem.0)),
                    )
                    .is_err()
                    {
                        let _ = GlobalFree(Some(mem));
                    }
                } else {
                    let _ = GlobalFree(Some(mem));
                }
            }
            let _ = CloseClipboard();
        }
    }
}

struct HostState {
    hwnd: HWND,
    app: InjectorApp,
    ui: Ui,
    surface: Surface,
    compositor: GlassCompositor,
    started: Instant,
    scale: f32,
    normal_placement: WindowPlacement,
    tracking_leave: bool,
    timer_active: bool,
    in_frame: bool,
    pending_frame: bool,
    max_btn_down: bool,
}

impl HostState {
    fn sync_metrics(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        self.scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };

        let mut rect = RECT::default();
        if unsafe { GetClientRect(self.hwnd, &mut rect) }.is_err() {
            return;
        }
        let iconic = unsafe { IsIconic(self.hwnd) }.as_bool();
        if iconic || rect.right <= 0 || rect.bottom <= 0 {
            return;
        }
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        let size = Size {
            w: rect.right as f32 / self.scale,
            h: rect.bottom as f32 / self.scale,
        };
        if !zoomed {
            let mut win_rect = RECT::default();
            if unsafe { GetWindowRect(self.hwnd, &mut win_rect) }.is_ok() {
                self.normal_placement = WindowPlacement {
                    position: (win_rect.left, win_rect.top),
                    width: size.w,
                    height: size.h,
                    maximized: false,
                };
            }
        }
        self.ui.resize(size, self.scale);
        self.ui.set_window_placement(WindowPlacement {
            maximized: zoomed,
            ..self.normal_placement
        });
    }

    fn render_frame(&mut self, force_present: bool) {
        if self.in_frame {
            self.pending_frame = true;
            return;
        }
        self.in_frame = true;
        loop {
            self.pending_frame = false;
            self.sync_metrics();
            self.ui.set_time(self.started.elapsed());

            let material = self.app.config.ui.effective_material();
            self.app.live_backdrop = self.compositor.live_glass_active(material);

            let app = &mut self.app;
            let dirty = self.ui.run(&mut |ui| app.describe(ui));

            // Sync WinRT HostBackdropBrush with any appearance changes made during this frame.
            let next_material = self.app.config.ui.effective_material();
            let next_spec = GlassSpec {
                material: next_material,
                dark: !self.app.config.ui.preset().is_light(),
                blur_sd: self.app.config.ui.effective_blur(),
            };
            self.compositor.apply(next_spec);

            let live_now = self.compositor.live_glass_active(next_material);
            if live_now != self.app.live_backdrop {
                self.app.live_backdrop = live_now;
                let app = &mut self.app;
                let _ = self.ui.run(&mut |ui| app.describe(ui));
            }

            let resized = self.surface.width != (self.ui.size().w * self.scale).round() as usize
                || self.surface.height != (self.ui.size().h * self.scale).round() as usize;
            if !dirty.is_empty() || resized || force_present {
                self.surface.redraw(&mut self.ui, dirty);
                self.compositor
                    .present(self.surface.width, self.surface.height, &self.surface.pixels);
            }

            if self.ui.take_minimize() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
                }
            }
            if let Some(maximize) = self.ui.take_maximized() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, if maximize { SW_MAXIMIZE } else { SW_RESTORE });
                }
            }
            if self.ui.quitting() {
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                self.in_frame = false;
                return;
            }

            self.update_timer();
            if !self.pending_frame {
                break;
            }
        }
        self.in_frame = false;
    }

    fn update_timer(&mut self) {
        if let Some(wait) = self.ui.wake_in() {
            let ms = wait.as_millis().clamp(1, 60_000) as u32;
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_WAKE, ms, None);
            }
            self.timer_active = true;
        } else if self.timer_active {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_WAKE);
            }
            self.timer_active = false;
        }
    }

    fn handle_close_request(&mut self) {
        self.ui.request_close();
        self.render_frame(false);
        if let Some(Ok(())) = self.ui.take_closing() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// Runs `InjectorApp` inside a true Windows 11 WinRT `HostBackdropBrush` DirectComposition window.
/// Returns `Err(app)` if DirectComposition/D3D11 cannot initialize, allowing clean `taut::run` fallback.
pub(crate) fn run(
    title: &str,
    placement: Option<WindowPlacement>,
    mut app: InjectorApp,
) -> Result<(), InjectorApp> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(_) => return Err(app),
    };
    let class_name = w!("FluffyInjectorGlassWindow");
    let icon = unsafe { LoadIconW(Some(hinstance.into()), PCWSTR(1 as *const u16)) }.unwrap_or_default();
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hIcon: icon,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let (init_x, init_y, init_w_dip, init_h_dip, start_max) = match placement {
        Some(p) => (
            p.position.0,
            p.position.1,
            p.width.max(MIN_WINDOW_SIZE[0]),
            p.height.max(MIN_WINDOW_SIZE[1]),
            p.maximized,
        ),
        None => (
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            DEFAULT_WINDOW_SIZE[0],
            DEFAULT_WINDOW_SIZE[1],
            false,
        ),
    };

    // Determine initial scale on target monitor so logical sizes open accurately.
    let probe_pt = if init_x == CW_USEDEFAULT {
        POINT { x: 0, y: 0 }
    } else {
        POINT {
            x: init_x,
            y: init_y,
        }
    };
    let (x, y, w_px, h_px) = compute_initial_rect(probe_pt, init_x, init_y, init_w_dip, init_h_dip);

    let wide_title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class_name,
            PCWSTR(wide_title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w_px,
            h_px,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => return Err(app),
    };

    // Scale logical DIPs to the target monitor's actual DPI before creating the swap chain.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let init_scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let (x, y, w_px, h_px) = compute_initial_rect(
        probe_pt,
        init_x,
        init_y,
        init_w_dip * init_scale,
        init_h_dip * init_scale,
    );
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            w_px,
            h_px,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    let initial_spec = GlassSpec {
        material: app.config.ui.effective_material(),
        dark: !app.config.ui.preset().is_light(),
        blur_sd: app.config.ui.effective_blur(),
    };
    let compositor = match GlassCompositor::new(hwnd, w_px as u32, h_px as u32, initial_spec) {
        Ok(c) => c,
        Err(_) => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(app);
        }
    };

    let mut ui = Ui::new(taut::platform::system_text(), Box::new(WinClipboard));
    ui.set_native_window_handle(Some(hwnd.0 as isize));
    ui.set_native_file_dialog(false);

    app.use_host_file_picker = true;
    app.live_backdrop = compositor.live_glass_active(initial_spec.material);

    let normal_placement = WindowPlacement {
        position: (x, y),
        width: init_w_dip,
        height: init_h_dip,
        maximized: false,
    };

    let state = Box::new(HostState {
        hwnd,
        app,
        ui,
        surface: Surface::default(),
        compositor,
        started: Instant::now(),
        scale: 1.0,
        normal_placement,
        tracking_leave: false,
        timer_active: false,
        in_frame: false,
        pending_frame: false,
        max_btn_down: false,
    });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        DragAcceptFiles(hwnd, true);
        HOST_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        // Trigger WM_NCCALCSIZE so the frameless client rect takes effect before first render.
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        (&mut *state_ptr).render_frame(true);
        let _ = ShowWindow(hwnd, if start_max { SW_SHOWMAXIMIZED } else { SW_SHOW });
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        HOST_HWND.store(0, Ordering::Relaxed);
        CoUninitialize();
    }
    Ok(())
}

fn compute_initial_rect(
    probe: POINT,
    init_x: i32,
    init_y: i32,
    w_dip: f32,
    h_dip: f32,
) -> (i32, i32, i32, i32) {
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    unsafe {
        let mon = MonitorFromPoint(probe, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            work = info.rcWork;
        }
    }
    let w_px = (w_dip.round() as i32).min(work.right - work.left);
    let h_px = (h_dip.round() as i32).min(work.bottom - work.top);
    let (x, y) = if init_x == CW_USEDEFAULT || init_y == CW_USEDEFAULT {
        (
            work.left + ((work.right - work.left - w_px) / 2).max(0),
            work.top + ((work.bottom - work.top - h_px) / 2).max(0),
        )
    } else {
        (
            init_x.clamp(work.left, (work.right - 120).max(work.left)),
            init_y.clamp(work.top, (work.bottom - 80).max(work.top)),
        )
    };
    (x, y, w_px.max(320), h_px.max(240))
}

fn current_mods() -> Mods {
    let down = |vk: u16| unsafe { (GetKeyState(i32::from(vk)) as u16 & 0x8000) != 0 };
    Mods {
        shift: down(VK_SHIFT.0),
        ctrl: down(VK_CONTROL.0),
        alt: down(VK_MENU.0),
    }
}

fn map_vk(vk: u16) -> Option<Key> {
    Some(match vk {
        x if x == VK_BACK.0 => Key::Backspace,
        x if x == VK_TAB.0 => Key::Tab,
        x if x == VK_RETURN.0 => Key::Enter,
        x if x == VK_ESCAPE.0 => Key::Escape,
        x if x == VK_SPACE.0 => Key::Space,
        x if x == VK_PRIOR.0 => Key::PageUp,
        x if x == VK_NEXT.0 => Key::PageDown,
        x if x == VK_END.0 => Key::End,
        x if x == VK_HOME.0 => Key::Home,
        x if x == VK_LEFT.0 => Key::Left,
        x if x == VK_UP.0 => Key::Up,
        x if x == VK_RIGHT.0 => Key::Right,
        x if x == VK_DOWN.0 => Key::Down,
        x if x == VK_DELETE.0 => Key::Delete,
        0x30..=0x39 => Key::Char(char::from(vk as u8)),
        0x41..=0x5A => Key::Char(char::from((vk as u8).to_ascii_lowercase())),
        0xBC => Key::Char(','),
        0xBE => Key::Char('.'),
        0xBF => Key::Char('/'),
        0xBD => Key::Char('-'),
        0xBB => Key::Char('='),
        x if (VK_F1.0..=VK_F12.0).contains(&x) => Key::F((x - VK_F1.0 + 1) as u8),
        _ => return None,
    })
}

fn client_point(lparam: LPARAM, scale: f32) -> taut::geom::Point {
    let x = (lparam.0 & 0xffff) as i16 as f32 / scale;
    let y = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
    pt(x, y)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut HostState;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 && unsafe { IsZoomed(hwnd) }.as_bool() {
                let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
                let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetMonitorInfoW(mon, &mut info) }.as_bool() {
                    params.rgrc[0] = info.rcWork;
                }
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            mmi.ptMinTrackSize.x = (MIN_WINDOW_SIZE[0] * state.scale).round() as i32;
            mmi.ptMinTrackSize.y = (MIN_WINDOW_SIZE[1] * state.scale).round() as i32;
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut p = POINT {
                x: (lparam.0 & 0xffff) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
            };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
            }
            let logical = pt(p.x as f32 / state.scale, p.y as f32 / state.scale);
            let resizable = !unsafe { IsZoomed(hwnd) }.as_bool();
            let code = match state.ui.hit_test(logical, resizable) {
                HitTest::Client => HTCLIENT,
                HitTest::TitleBar => HTCAPTION,
                HitTest::MaximizeButton => HTMAXBUTTON,
                HitTest::Edge(-1, -1) => HTTOPLEFT,
                HitTest::Edge(1, -1) => HTTOPRIGHT,
                HitTest::Edge(-1, 1) => HTBOTTOMLEFT,
                HitTest::Edge(1, 1) => HTBOTTOMRIGHT,
                HitTest::Edge(-1, 0) => HTLEFT,
                HitTest::Edge(1, 0) => HTRIGHT,
                HitTest::Edge(0, -1) => HTTOP,
                HitTest::Edge(0, 1) => HTBOTTOM,
                _ => HTCLIENT,
            };
            LRESULT(code as isize)
        }
        WM_NCLBUTTONDOWN if wparam.0 as u32 == HTMAXBUTTON => {
            state.max_btn_down = true;
            LRESULT(0)
        }
        WM_NCLBUTTONUP if wparam.0 as u32 == HTMAXBUTTON => {
            if state.max_btn_down {
                state.max_btn_down = false;
                let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
                unsafe {
                    let _ = ShowWindow(hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
                }
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xffff) as u32 == HTCLIENT {
                let id = match state.ui.cursor() {
                    Cursor::Hand => IDC_HAND,
                    Cursor::Text => IDC_IBEAM,
                    Cursor::ResizeX => IDC_SIZEWE,
                    Cursor::ResizeY => IDC_SIZENS,
                    _ => IDC_ARROW,
                };
                if let Ok(cur) = unsafe { LoadCursorW(None, id) } {
                    unsafe {
                        SetCursor(Some(cur));
                    }
                    return LRESULT(1);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                    state.tracking_leave = true;
                }
            }
            let pos = client_point(lparam, state.scale);
            if state.ui.event(Event::Move(pos)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            if state.ui.event(Event::Leave) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            unsafe {
                SetCapture(hwnd);
            }
            let pos = client_point(lparam, state.scale);
            let _ = state.ui.event(Event::Move(pos));
            let btn = match msg {
                WM_RBUTTONDOWN => Button::Right,
                WM_MBUTTONDOWN => Button::Middle,
                _ => Button::Left,
            };
            if state.ui.event(Event::Press(btn, current_mods())) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let pos = client_point(lparam, state.scale);
            let _ = state.ui.event(Event::Move(pos));
            let _ = state.ui.event(Event::Press(Button::Left, current_mods()));
            state.render_frame(false);
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let pos = client_point(lparam, state.scale);
            let _ = state.ui.event(Event::Move(pos));
            let btn = match msg {
                WM_RBUTTONUP => Button::Right,
                WM_MBUTTONUP => Button::Middle,
                _ => Button::Left,
            };
            if state.ui.event(Event::Release(btn)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            if state.ui.event(Event::Wheel(0.0, -delta * 48.0)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            if state.ui.event(Event::Wheel(delta * 48.0, 0.0)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let mods = current_mods();
            let _ = state.ui.event(Event::ModifiersChanged(mods));
            if let Some(key) = map_vk(wparam.0 as u16) {
                if state.ui.event(Event::Key(key, mods)) {
                    state.render_frame(false);
                }
            }
            if msg == WM_SYSKEYDOWN {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            } else {
                LRESULT(0)
            }
        }
        WM_KEYUP => {
            let mods = current_mods();
            let _ = state.ui.event(Event::ModifiersChanged(mods));
            if let Some(key) = map_vk(wparam.0 as u16) {
                if state.ui.event(Event::KeyUp(key)) {
                    state.render_frame(false);
                }
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let code = wparam.0 as u32;
            if code >= 0x20 && code != 0x7f {
                if let Some(ch) = char::from_u32(code) {
                    let mut buf = [0u8; 4];
                    let s = ch.encode_utf8(&mut buf);
                    if state.ui.event(Event::Text(s.to_owned())) {
                        state.render_frame(false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            if state.ui.event(Event::Focused(true)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            state.max_btn_down = false;
            let _ = state.ui.event(Event::ModifiersChanged(Mods::NONE));
            if state.ui.event(Event::Focused(false)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut c_void);
            let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
            let mut paths = Vec::with_capacity(count as usize);
            for idx in 0..count {
                let len = unsafe { DragQueryFileW(hdrop, idx, None) };
                if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    unsafe {
                        DragQueryFileW(hdrop, idx, Some(&mut buf));
                    }
                    paths.push(PathBuf::from(OsString::from_wide(&buf[..len as usize])));
                }
            }
            unsafe { DragFinish(hdrop) };
            if !paths.is_empty() && state.ui.event(Event::FilesDropped(paths)) {
                state.render_frame(false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            state.render_frame(true);
            LRESULT(0)
        }
        WM_SIZE | WM_MOVE => {
            state.render_frame(msg == WM_SIZE);
            LRESULT(0)
        }
        WM_PAINT => {
            state.render_frame(true);
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_TIMER if wparam.0 == TIMER_WAKE => {
            state.render_frame(false);
            LRESULT(0)
        }
        WM_APP_WAKE => {
            state.render_frame(false);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            state.compositor.refresh_system_policy();
            state.render_frame(true);
            LRESULT(0)
        }
        WM_CLOSE => {
            state.handle_close_request();
            LRESULT(0)
        }
        WM_NCDESTROY => {
            HOST_HWND.store(0, Ordering::Relaxed);
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
