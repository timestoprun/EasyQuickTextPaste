#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(unsafe_op_in_unsafe_fn)]

mod about;
mod config;
mod paste;
mod picker;
mod settings;
mod startup;

use config::{Config, Hotkey, Language};
use paste::{ClipboardError, PasteOutcome, PasteTarget};
use std::cell::RefCell;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows_sys::Win32::UI::Controls::{
    ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const APP_NAME: &str = "EasyQuickTextPaste";
// Keep the original names so a running 0.2 process cannot claim the shortcut
// and settings file at the same time as this version.
const MAIN_CLASS: *const u16 = w!("QuickTextPasteMessageWindow");
const WM_TRAY: u32 = WM_APP + 1;
const WM_OPEN_SETTINGS: u32 = WM_APP + 2;
const WM_SHOW_STATUS: u32 = WM_APP + 3;
const TRAY_ID: u32 = 1;
const PASTE_TIMER: usize = 1;
const TRAY_TIMER: usize = 2;
const HOTKEY_A: i32 = 1;
const HOTKEY_B: i32 = 2;
const MENU_SETTINGS: usize = 101;
const MENU_QUIT: usize = 102;
const MENU_ABOUT: usize = 103;

struct PendingPaste {
    target: PasteTarget,
    clipboard: u32,
    deadline: Instant,
}

struct App {
    instance: HINSTANCE,
    config: Config,
    config_failed: bool,
    registered: Option<i32>,
    picker: HWND,
    picker_target: Option<PasteTarget>,
    pending: Option<PendingPaste>,
    taskbar_created: u32,
    tray_present: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with_borrow_mut(|slot| f(slot.as_mut().expect("initialized before creating windows")))
}

fn language() -> Language {
    APP.with_borrow(|slot| {
        slot.as_ref()
            .map(|state| state.config.language)
            .unwrap_or_default()
    })
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn set_field<const N: usize>(field: &mut [u16; N], text: &str) {
    let mut used = 0;
    for ch in text.chars() {
        let mut units = [0; 2];
        let encoded = ch.encode_utf16(&mut units);
        if used + encoded.len() >= N {
            break;
        }
        field[used..used + encoded.len()].copy_from_slice(encoded);
        used += encoded.len();
    }
}

unsafe fn message(owner: HWND, text: &str, icon: MESSAGEBOX_STYLE) {
    MessageBoxW(
        owner,
        wide(text).as_ptr(),
        w!("EasyQuickTextPaste"),
        MB_OK | icon,
    );
}

fn main() {
    if let Err(error) = unsafe { run() } {
        unsafe {
            message(
                null_mut(),
                &format!(
                    "{}\n{error}",
                    language().text(
                        "無法啟動 EasyQuickTextPaste。",
                        "Unable to start EasyQuickTextPaste.",
                    )
                ),
                MB_ICONERROR,
            );
        }
    }
}

unsafe fn run() -> io::Result<()> {
    let mutex = CreateMutexW(null(), 0, w!("Local\\QuickTextPaste-6E5A5151"));
    if mutex.is_null() {
        return Err(io::Error::last_os_error());
    }
    let existing = GetLastError() == ERROR_ALREADY_EXISTS;
    if existing {
        if !std::env::args_os().skip(1).any(|arg| arg == "--startup") {
            let running = FindWindowW(MAIN_CLASS, null());
            if !running.is_null() {
                let mut title = [0; 64];
                let len = GetWindowTextW(running, title.as_mut_ptr(), title.len() as i32);
                if String::from_utf16_lossy(&title[..len as usize]) == APP_NAME {
                    PostMessageW(running, WM_OPEN_SETTINGS, 0, 0);
                } else {
                    let language = Config::load().unwrap_or_default().language;
                    message(null_mut(), language.text(
                        "請先從右下角的通知區結束舊版 QuickTextPaste，再開啟 EasyQuickTextPaste。",
                        "Quit the previous QuickTextPaste from the notification area, then open EasyQuickTextPaste.",
                    ), MB_ICONINFORMATION);
                }
            }
        }
        CloseHandle(mutex);
        return Ok(());
    }
    let result = run_primary();
    CloseHandle(mutex);
    result
}

unsafe fn run_primary() -> io::Result<()> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let controls = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_WIN95_CLASSES,
    };
    InitCommonControlsEx(&controls);
    let instance = GetModuleHandleW(null());
    let loaded = Config::load();
    let config_failed = loaded.is_err();
    let config = loaded.unwrap_or_default();
    APP.with_borrow_mut(|slot| {
        *slot = Some(App {
            instance,
            config,
            config_failed,
            registered: None,
            picker: null_mut(),
            picker_target: None,
            pending: None,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            tray_present: false,
        });
    });
    let window_class = WNDCLASSW {
        hInstance: instance,
        lpfnWndProc: Some(window_proc),
        lpszClassName: MAIN_CLASS,
        ..Default::default()
    };
    if RegisterClassW(&window_class) == 0 {
        return Err(io::Error::last_os_error());
    }
    picker::register(instance)?;
    settings::register(instance)?;
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        MAIN_CLASS,
        w!("EasyQuickTextPaste"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        instance,
        null::<c_void>(),
    );
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let hotkey = app(|state| state.config.hotkey);
    if register_hotkey(hwnd, HOTKEY_A, hotkey) {
        app(|state| state.registered = Some(HOTKEY_A));
    }
    if !add_tray(hwnd) {
        SetTimer(hwnd, TRAY_TIMER, 1500, None);
        open_settings(hwnd);
    }
    PostMessageW(hwnd, WM_SHOW_STATUS, 0, 0);
    let mut msg = MSG::default();
    loop {
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Ok(()),
            _ => {}
        }
        if !picker::handle_message(&msg) && !settings::handle_keyboard(&msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn register_hotkey(owner: HWND, id: i32, hotkey: Hotkey) -> bool {
    let supported = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
    hotkey.key > 0
        && hotkey.key < 255
        && hotkey.modifiers & (MOD_CONTROL | MOD_ALT) != 0
        && hotkey.modifiers & !supported == 0
        && RegisterHotKey(owner, id, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) != 0
}

unsafe fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    }
}

unsafe fn add_tray(hwnd: HWND) -> bool {
    let mut info = notify_data(hwnd);
    info.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    info.uCallbackMessage = WM_TRAY;
    info.hIcon = LoadIconW(app(|state| state.instance), 1usize as *const u16);
    if info.hIcon.is_null() {
        info.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    set_field(&mut info.szTip, tray_tip());
    let added = Shell_NotifyIconW(NIM_ADD, &info) != 0;
    app(|state| state.tray_present = added);
    added
}

fn tray_tip() -> &'static str {
    if app(|state| state.registered.is_some()) {
        return APP_NAME;
    }
    language().text(
        "EasyQuickTextPaste｜快捷鍵未啟用",
        "EasyQuickTextPaste | Hotkey unavailable",
    )
}

unsafe fn refresh_tray_tip(hwnd: HWND) {
    let mut info = notify_data(hwnd);
    info.uFlags = NIF_TIP;
    set_field(&mut info.szTip, tray_tip());
    Shell_NotifyIconW(NIM_MODIFY, &info);
}

unsafe fn notify(hwnd: HWND, text: &str, icon: NOTIFY_ICON_INFOTIP_FLAGS) {
    if !app(|state| state.tray_present) {
        message(hwnd, text, MB_ICONINFORMATION);
        return;
    }
    let mut info = notify_data(hwnd);
    info.uFlags = NIF_INFO;
    info.dwInfoFlags = icon;
    set_field(&mut info.szInfoTitle, APP_NAME);
    set_field(&mut info.szInfo, text);
    Shell_NotifyIconW(NIM_MODIFY, &info);
}

unsafe fn tray_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let language = language();
    if app(|state| state.registered.is_none()) {
        let status = wide(language.text("快捷鍵未啟用", "Hotkey unavailable"));
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
    let settings = wide(language.text("設定", "Settings"));
    let about = wide(language.text("關於 EasyQuickTextPaste", "About EasyQuickTextPaste"));
    let quit = wide(language.text("結束", "Quit"));
    AppendMenuW(menu, MF_STRING, MENU_SETTINGS, settings.as_ptr());
    AppendMenuW(menu, MF_STRING, MENU_ABOUT, about.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, MENU_QUIT, quit.as_ptr());
    let mut point = POINT::default();
    GetCursorPos(&mut point);
    SetForegroundWindow(hwnd);
    let selection = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD,
        point.x,
        point.y,
        0,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match selection as usize {
        MENU_SETTINGS => open_settings(hwnd),
        MENU_ABOUT => about::show(hwnd, language),
        MENU_QUIT => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe fn open_settings(owner: HWND) {
    let existing = settings::active_window();
    if !existing.is_null() {
        ShowWindow(existing, SW_RESTORE);
        SetForegroundWindow(existing);
        return;
    }
    let (instance, config) = app(|state| (state.instance, state.config.clone()));
    match settings::open(owner, instance, &config) {
        Ok(_) => {}
        Err(error) => message(
            owner,
            &format!(
                "{}\n{error}",
                config
                    .language
                    .text("無法開啟設定。", "Unable to open settings.",)
            ),
            MB_ICONERROR,
        ),
    }
}

pub(crate) unsafe fn save_settings(owner: HWND, settings_window: HWND, candidate: &Config) -> bool {
    let language = language();
    let (active, original, failed, was_starting) = app(|state| {
        (
            state.registered,
            state.config.hotkey,
            state.config_failed,
            state.config.start_with_windows,
        )
    });
    if failed {
        message(
            settings_window,
            language.text(
                "設定檔目前無法讀取。請修正或移出設定檔後，再重新開啟工具。",
                "Settings cannot be read. Repair or move the settings file, then restart the app.",
            ),
            MB_ICONERROR,
        );
        return false;
    }
    let hotkey_changed = original != candidate.hotkey;
    let trial = if active == Some(HOTKEY_A) {
        HOTKEY_B
    } else {
        HOTKEY_A
    };
    let registered_trial =
        (hotkey_changed || active.is_none()) && register_hotkey(owner, trial, candidate.hotkey);
    if hotkey_changed && !registered_trial {
        message(
            settings_window,
            language.text(
                "無法啟用這組快捷鍵。請選擇另一組包含 Ctrl 或 Alt 的組合。",
                "This shortcut is unavailable. Choose another combination that includes Ctrl or Alt.",
            ),
            MB_ICONWARNING,
        );
        return false;
    }
    let startup_change = if was_starting || candidate.start_with_windows {
        startup::StartupChange::apply(candidate.start_with_windows).map(Some)
    } else {
        Ok(None)
    };
    let startup = match startup_change {
        Ok(change) => change,
        Err(error) => {
            if registered_trial {
                UnregisterHotKey(owner, trial);
            }
            let description = language.text(
                "無法更新自動啟動設定，請再試一次。",
                "Unable to update startup settings. Please try again.",
            );
            message(
                settings_window,
                &format!("{description}\n{error}"),
                MB_ICONERROR,
            );
            return false;
        }
    };
    if let Err(error) = candidate.save() {
        if registered_trial {
            UnregisterHotKey(owner, trial);
        }
        let description = language.text(
            "無法儲存設定。請再試一次。",
            "Unable to save settings. Please try again.",
        );
        let mut detail = format!("{description}\n{error}");
        if let Some(startup) = startup
            && let Err(restore_error) = startup.restore()
        {
            let description = language.text(
                "先前的自動啟動狀態也無法還原。",
                "The previous startup setting could not be restored.",
            );
            detail.push_str(&format!("\n\n{description}\n{restore_error}"));
        }
        message(settings_window, &detail, MB_ICONERROR);
        return false;
    }
    if registered_trial {
        if let Some(id) = active {
            UnregisterHotKey(owner, id);
        }
        app(|state| state.registered = Some(trial));
    }
    app(|state| state.config = candidate.clone());
    refresh_tray_tip(owner);
    true
}

unsafe fn open_picker(hwnd: HWND, hotkey_id: i32) {
    let (instance, active, existing) =
        app(|state| (state.instance, state.registered, state.picker));
    let foreground = GetForegroundWindow();
    if active != Some(hotkey_id)
        || !existing.is_null()
        || (!foreground.is_null()
            && GetWindowThreadProcessId(foreground, null_mut()) == GetCurrentThreadId())
    {
        return;
    }
    let (groups, language) = app(|state| (state.config.groups.clone(), state.config.language));
    let target = paste::capture_target();
    match picker::open(hwnd, instance, &groups, language) {
        Ok(picker) => app(|state| {
            state.picker = picker;
            state.picker_target = target;
        }),
        Err(error) => notify(
            hwnd,
            &format!(
                "{} {error}",
                language.text("無法顯示文字選單。", "Unable to open the paste menu.",)
            ),
            NIIF_ERROR,
        ),
    }
}

unsafe fn close_picker(hwnd: HWND) {
    KillTimer(hwnd, PASTE_TIMER);
    let window = app(|state| {
        state.pending = None;
        state.picker_target = None;
        std::mem::replace(&mut state.picker, null_mut())
    });
    if !window.is_null() {
        DestroyWindow(window);
    }
}

fn manual_paste() -> &'static str {
    language().text(
        "文字已複製，請點回輸入位置後按 Ctrl+V。",
        "Text copied. Click the destination and press Ctrl+V.",
    )
}

unsafe fn choose(hwnd: HWND, window: HWND, group: usize) {
    let selection = app(|state| {
        if state.picker != window || state.pending.is_some() {
            return None;
        }
        state
            .config
            .groups
            .get(group)
            .filter(|text| !text.trim().is_empty())
            .map(|text| (text.clone(), state.picker_target))
    });
    let Some((text, target)) = selection else {
        return;
    };
    let clipboard = match paste::copy_text(hwnd, &text) {
        Ok(stamp) => stamp,
        Err(error) => {
            close_picker(hwnd);
            let language = language();
            let text = match error {
                ClipboardError::Busy => language.text(
                    "剪貼簿忙碌，請再試一次。",
                    "The clipboard is busy. Please try again.",
                ),
                ClipboardError::WriteFailed => language.text(
                    "無法複製文字，請再試一次。",
                    "Unable to copy text. Please try again.",
                ),
            };
            notify(hwnd, text, NIIF_WARNING);
            return;
        }
    };
    let Some(target) = target else {
        close_picker(hwnd);
        notify(hwnd, manual_paste(), NIIF_INFO);
        return;
    };
    app(|state| {
        state.pending = Some(PendingPaste {
            target,
            clipboard,
            deadline: Instant::now() + Duration::from_millis(900),
        });
    });
    if SetTimer(hwnd, PASTE_TIMER, 20, None) == 0 {
        close_picker(hwnd);
        notify(hwnd, manual_paste(), NIIF_INFO);
    }
}

unsafe fn finish_paste(hwnd: HWND) {
    let attempt = app(|state| {
        state.pending.as_ref().map(|pending| {
            (
                pending.target,
                state.picker,
                state.config.hotkey.key,
                pending.clipboard,
                pending.deadline,
            )
        })
    });
    let Some((target, window, key, clipboard, deadline)) = attempt else {
        return;
    };
    let outcome = paste::paste_into(target, window, key, clipboard);
    let note = match outcome {
        PasteOutcome::WaitingForKeyRelease if Instant::now() < deadline => return,
        PasteOutcome::Sent => None,
        PasteOutcome::ClipboardChanged => Some(language().text(
            "剪貼簿內容已變更，請重新選取文字組。",
            "The clipboard changed. Select the text group again.",
        )),
        PasteOutcome::ManualPaste | PasteOutcome::WaitingForKeyRelease => Some(manual_paste()),
    };
    close_picker(hwnd);
    if let Some(text) = note {
        notify(hwnd, text, NIIF_INFO);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY if matches!(lparam as u32, WM_LBUTTONUP | WM_CONTEXTMENU | WM_RBUTTONUP) => {
            tray_menu(hwnd)
        }
        WM_OPEN_SETTINGS => open_settings(hwnd),
        WM_SHOW_STATUS => {
            let language = language();
            if app(|state| state.config_failed) {
                notify(
                    hwnd,
                    language.text(
                        "設定檔無法讀取。請檢查 %LOCALAPPDATA%\\QuickTextPaste\\settings.json。",
                        "Cannot read settings. Check %LOCALAPPDATA%\\QuickTextPaste\\settings.json.",
                    ),
                    NIIF_ERROR,
                );
            } else if app(|state| state.registered.is_none()) {
                notify(
                    hwnd,
                    language.text(
                        "快捷鍵未啟用。請從右下角圖示開啟設定並選擇另一組快捷鍵。",
                        "The shortcut is unavailable. Open Settings from the notification area and choose another shortcut.",
                    ),
                    NIIF_WARNING,
                );
            }
        }
        WM_HOTKEY => open_picker(hwnd, wparam as i32),
        picker::WM_PICKER_CHOOSE => choose(hwnd, wparam as HWND, lparam as usize),
        picker::WM_PICKER_CANCEL => {
            if app(|state| state.picker == wparam as HWND && state.pending.is_none()) {
                close_picker(hwnd);
            }
        }
        picker::WM_PICKER_EDIT => {
            if app(|state| state.picker == wparam as HWND && state.pending.is_none()) {
                close_picker(hwnd);
                open_settings(hwnd);
            }
        }
        WM_TIMER if wparam == PASTE_TIMER => finish_paste(hwnd),
        WM_TIMER if wparam == TRAY_TIMER => {
            if add_tray(hwnd) {
                KillTimer(hwnd, TRAY_TIMER);
            }
        }
        WM_DESTROY => {
            close_picker(hwnd);
            if let Some(id) = app(|state| state.registered) {
                UnregisterHotKey(hwnd, id);
            }
            Shell_NotifyIconW(NIM_DELETE, &notify_data(hwnd));
            PostQuitMessage(0);
        }
        _ if msg != 0 && msg == app(|state| state.taskbar_created) => {
            if !add_tray(hwnd) {
                SetTimer(hwnd, TRAY_TIMER, 1500, None);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    0
}
