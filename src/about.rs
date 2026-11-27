use std::cell::Cell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, S_OK, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_INFORMATION_ICON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_ENABLE_HYPERLINKS, TDF_SIZE_TO_CONTENT, TDF_USE_HICON_MAIN,
    TDN_CREATED, TDN_DESTROYED, TDN_HYPERLINK_CLICKED, TaskDialogIndirect,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDCLOSE, IsWindowVisible, LoadIconW, MB_ICONINFORMATION, MB_OK, MessageBoxW, SW_SHOWNORMAL,
    SetForegroundWindow,
};
use windows_sys::core::HRESULT;
use windows_sys::w;

use crate::{config::Language, wide};

const APP_NAME: &str = "EasyQuickTextPaste";

thread_local! {
    static ABOUT_WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub fn show(owner: HWND, language: Language) {
    let existing = ABOUT_WINDOW.get();
    if !existing.is_null() {
        unsafe { SetForegroundWindow(existing) };
        return;
    }

    let version = env!("CARGO_PKG_VERSION");
    let date = include_str!("../RELEASE_DATE").trim();
    let title = wide(language.text("關於 EasyQuickTextPaste", "About EasyQuickTextPaste"));
    let body_text = format!(
        "{} {version}\n{} {date}\n\n© 2026 Jax\n{}",
        language.text("版本", "Version"),
        language.text("發行日期", "Release date"),
        language.text("MIT 授權", "MIT License"),
    );
    let body = wide(&body_text);
    let close = wide(language.text("關閉", "Close"));
    let button = TASKDIALOG_BUTTON {
        nButtonID: IDCLOSE,
        pszButtonText: close.as_ptr(),
    };

    // The build script validates nonempty repository URLs before compiling this dialog.
    let repository = option_env!("EASY_QUICK_TEXT_PASTE_REPOSITORY").filter(|url| !url.is_empty());
    let destination = repository.map(wide);
    let footer = repository.map(|url| {
        let label = language.text("GitHub 專案", "GitHub repository");
        wide(&format!("<A HREF=\"{url}\">{label}</A>"))
    });
    let icon = unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as *const u16) };
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    if repository.is_some() {
        flags |= TDF_ENABLE_HYPERLINKS;
    }
    let main_icon = if icon.is_null() {
        TASKDIALOGCONFIG_0 {
            pszMainIcon: TD_INFORMATION_ICON,
        }
    } else {
        flags |= TDF_USE_HICON_MAIN;
        TASKDIALOGCONFIG_0 { hMainIcon: icon }
    };
    let dialog = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: if unsafe { IsWindowVisible(owner) } != 0 {
            owner
        } else {
            null_mut()
        },
        dwFlags: flags,
        pszWindowTitle: title.as_ptr(),
        Anonymous1: main_icon,
        pszMainInstruction: w!("EasyQuickTextPaste"),
        pszContent: body.as_ptr(),
        cButtons: 1,
        pButtons: &button,
        nDefaultButton: IDCLOSE,
        pszFooter: footer.as_ref().map_or(null(), |text| text.as_ptr()),
        pfCallback: Some(dialog_event),
        lpCallbackData: destination.as_ref().map_or(0, |url| url.as_ptr() as isize),
        ..Default::default()
    };
    let result = unsafe { TaskDialogIndirect(&dialog, null_mut(), null_mut(), null_mut()) };
    ABOUT_WINDOW.set(null_mut());
    if result < 0 {
        let fallback = wide(&format!("{APP_NAME}\n\n{body_text}"));
        unsafe {
            MessageBoxW(
                owner,
                fallback.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            )
        };
    }
}

unsafe extern "system" fn dialog_event(
    hwnd: HWND,
    message: u32,
    _: WPARAM,
    _: LPARAM,
    destination: isize,
) -> HRESULT {
    match message as i32 {
        TDN_CREATED => ABOUT_WINDOW.set(hwnd),
        TDN_DESTROYED => ABOUT_WINDOW.set(null_mut()),
        TDN_HYPERLINK_CLICKED if destination != 0 => {
            // The validated destination lives for the duration of TaskDialogIndirect.
            unsafe {
                ShellExecuteW(
                    hwnd,
                    w!("open"),
                    destination as *const u16,
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
        }
        _ => {}
    }
    S_OK
}
