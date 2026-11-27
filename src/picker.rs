use crate::config::Language;
use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub const WM_PICKER_CHOOSE: u32 = WM_APP + 10;
pub const WM_PICKER_CANCEL: u32 = WM_APP + 11;
pub const WM_PICKER_EDIT: u32 = WM_APP + 12;

const CLASS: *const u16 = w!("QuickTextPastePicker");
const EDIT_BUTTON: usize = 101;

struct Picker {
    owner: HWND,
    window: HWND,
    list: HWND,
    button: HWND,
    indices: Vec<usize>,
    body_font: HFONT,
    title_font: HFONT,
}

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

pub unsafe fn register(instance: HINSTANCE) -> io::Result<()> {
    let class = WNDCLASSW {
        hInstance: instance,
        lpszClassName: CLASS,
        lpfnWndProc: Some(window_proc),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn preview(text: &str) -> Option<String> {
    let first = text.lines().find(|line| !line.trim().is_empty())?.trim();
    let mut characters = first.chars();
    let mut short: String = characters.by_ref().take(38).collect();
    if characters.next().is_some() {
        short.push('…');
    }
    Some(short)
}

unsafe fn font(dpi: u32, size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -(size * dpi as i32 / 96),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET.into(),
        OUT_DEFAULT_PRECIS.into(),
        CLIP_DEFAULT_PRECIS.into(),
        CLEARTYPE_QUALITY.into(),
        DEFAULT_PITCH.into(),
        w!("Segoe UI"),
    )
}

pub unsafe fn open(
    owner: HWND,
    instance: HINSTANCE,
    groups: &[String],
    language: Language,
) -> io::Result<HWND> {
    let entries: Vec<_> = groups
        .iter()
        .enumerate()
        .filter_map(|(index, text)| preview(text).map(|label| (index, label)))
        .collect();
    let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(monitor, &mut monitor_info);
    let work = monitor_info.rcWork;
    let title = crate::wide(language.text("選擇要貼上的文字", "Choose text to paste"));
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        CLASS,
        title.as_ptr(),
        WS_POPUP | WS_BORDER,
        work.left + 4,
        work.top + 4,
        500,
        250,
        owner,
        null_mut(),
        instance,
        null(),
    );
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    let dpi = GetDpiForWindow(window).max(96);
    let scale = |value: i32| value * dpi as i32 / 96;
    let width = scale(560).min((work.right - work.left - scale(16)).max(scale(280)));
    let height = if entries.is_empty() {
        scale(154)
    } else {
        scale(120 + entries.len().min(8) as i32 * 28)
    };
    let left = work.left + (work.right - work.left - width) / 2;
    let top = work.top + (work.bottom - work.top - height) / 3;
    SetWindowPos(
        window,
        HWND_TOPMOST,
        left,
        top,
        width,
        height,
        SWP_NOACTIVATE,
    );

    let empty_heading = crate::wide(language.text("還沒有常用文字", "No saved text yet"));
    let label = if entries.is_empty() {
        &empty_heading
    } else {
        &title
    };
    let heading = CreateWindowExW(
        0,
        w!("STATIC"),
        label.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        scale(22),
        scale(17),
        width - scale(44),
        scale(29),
        window,
        null_mut(),
        instance,
        null(),
    );
    let (list, button) = if entries.is_empty() {
        let edit_label = crate::wide(language.text("編輯常用文字", "Edit saved text"));
        let button = CreateWindowExW(
            0,
            w!("BUTTON"),
            edit_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            scale(22),
            scale(58),
            scale(148),
            scale(34),
            window,
            EDIT_BUTTON as HMENU,
            instance,
            null(),
        );
        (null_mut(), button)
    } else {
        let list = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("LISTBOX"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | LBS_NOINTEGRALHEIGHT as u32,
            scale(22),
            scale(55),
            width - scale(44),
            height - scale(108),
            window,
            null_mut(),
            instance,
            null(),
        );
        (list, null_mut())
    };
    let hint = crate::wide(if entries.is_empty() {
        language.text("Esc　關閉", "Esc Close")
    } else {
        language.text(
            "1–9　依組號貼上　　 ↑↓　選取　　Enter　貼上　　Esc　關閉",
            "1–9 Paste group   ↑↓ Select   Enter Paste   Esc Close",
        )
    });
    let footer = CreateWindowExW(
        0,
        w!("STATIC"),
        hint.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        scale(22),
        height - scale(38),
        width - scale(44),
        scale(25),
        window,
        null_mut(),
        instance,
        null(),
    );
    if heading.is_null() || footer.is_null() || (button.is_null() && list.is_null()) {
        let error = io::Error::last_os_error();
        DestroyWindow(window);
        return Err(error);
    }
    let body_font = font(dpi, 17, FW_NORMAL as i32);
    let title_font = font(dpi, 22, FW_SEMIBOLD as i32);
    for control in [list, button, footer]
        .into_iter()
        .filter(|handle| !handle.is_null())
    {
        SendMessageW(control, WM_SETFONT, body_font as usize, 0);
    }
    SendMessageW(heading, WM_SETFONT, title_font as usize, 0);
    if !list.is_null() {
        SendMessageW(list, LB_SETITEMHEIGHT, 0, scale(28) as isize);
        for (index, description) in &entries {
            let number = index + 1;
            let group = match language {
                Language::TraditionalChinese => format!("第 {number} 組"),
                Language::English => format!("Group {number}"),
            };
            let item = crate::wide(&format!("  {group}     {description}"));
            if SendMessageW(list, LB_ADDSTRING, 0, item.as_ptr() as LPARAM) < 0 {
                DestroyWindow(window);
                DeleteObject(body_font as HGDIOBJ);
                DeleteObject(title_font as HGDIOBJ);
                return Err(io::Error::other(
                    language.text("無法載入文字組清單", "Could not load the text groups"),
                ));
            }
        }
        SendMessageW(list, LB_SETCURSEL, 0, 0);
    }
    PICKER.with_borrow_mut(|slot| {
        *slot = Some(Picker {
            owner,
            window,
            list,
            button,
            indices: entries.into_iter().map(|(index, _)| index).collect(),
            body_font,
            title_font,
        });
    });
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    SetFocus(if list.is_null() { button } else { list });
    if GetForegroundWindow() != window {
        DestroyWindow(window);
        return Err(io::Error::other(
            language.text("選單未取得焦點", "The picker could not take focus"),
        ));
    }
    Ok(window)
}

unsafe fn send(owner: HWND, window: HWND, msg: u32, group: usize) {
    PostMessageW(owner, msg, window as usize, group as isize);
}

pub unsafe fn handle_message(msg: &MSG) -> bool {
    let Some((owner, window, list, button)) = PICKER.with_borrow(|slot| {
        slot.as_ref()
            .map(|picker| (picker.owner, picker.window, picker.list, picker.button))
    }) else {
        return false;
    };
    if msg.hwnd != window && msg.hwnd != list && msg.hwnd != button {
        return false;
    }
    let row = match (msg.message, msg.wParam as u16) {
        (WM_KEYDOWN, VK_ESCAPE) => {
            send(owner, window, WM_PICKER_CANCEL, 0);
            return true;
        }
        (WM_KEYDOWN, VK_RETURN) if list.is_null() => {
            send(owner, window, WM_PICKER_EDIT, 0);
            return true;
        }
        (WM_KEYDOWN, VK_RETURN) => SendMessageW(list, LB_GETCURSEL, 0, 0),
        (WM_KEYDOWN, key @ (0x31..=0x39 | VK_NUMPAD1..=VK_NUMPAD9)) if !list.is_null() => {
            if msg.lParam & (1 << 30) == 0
                && [VK_CONTROL, VK_MENU, VK_SHIFT]
                    .into_iter()
                    .all(|vk| GetKeyState(vk as i32) >= 0)
            {
                let group = if key < VK_NUMPAD1 {
                    key - 0x31
                } else {
                    key - VK_NUMPAD1
                };
                let exists = PICKER.with_borrow(|slot| {
                    slot.as_ref()
                        .is_some_and(|picker| picker.indices.contains(&(group as usize)))
                });
                if exists {
                    send(owner, window, WM_PICKER_CHOOSE, group as usize);
                }
            }
            return true;
        }
        (WM_LBUTTONUP, _) if msg.hwnd == list && !list.is_null() => {
            let item = SendMessageW(list, LB_ITEMFROMPOINT, 0, msg.lParam) as u32;
            if item >> 16 != 0 {
                return false;
            }
            let index = (item & 0xffff) as usize;
            let mut item_rect = RECT::default();
            let point = POINT {
                x: msg.lParam as i16 as i32,
                y: (msg.lParam >> 16) as i16 as i32,
            };
            if SendMessageW(
                list,
                LB_GETITEMRECT,
                index,
                &mut item_rect as *mut RECT as isize,
            ) < 0
                || PtInRect(&item_rect, point) == 0
            {
                return false;
            }
            index as isize
        }
        _ => return false,
    };
    if row >= 0 {
        let group = PICKER.with_borrow(|slot| slot.as_ref()?.indices.get(row as usize).copied());
        if let Some(group) = group {
            send(owner, window, WM_PICKER_CHOOSE, group);
        }
    }
    // Let the list box finish its mouse capture and selection before the owner pastes.
    msg.message != WM_LBUTTONUP
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let owner = PICKER.with_borrow(|slot| {
        slot.as_ref()
            .filter(|picker| picker.window == hwnd)
            .map(|picker| picker.owner)
    });
    match (msg, owner) {
        (WM_ACTIVATE, Some(owner)) if wparam as u16 as u32 == WA_INACTIVE => {
            send(owner, hwnd, WM_PICKER_CANCEL, 0);
        }
        (WM_COMMAND, Some(owner)) if wparam & 0xffff == EDIT_BUTTON => {
            send(owner, hwnd, WM_PICKER_EDIT, 0);
        }
        (WM_CLOSE, Some(owner)) => send(owner, hwnd, WM_PICKER_CANCEL, 0),
        (WM_NCDESTROY, Some(_)) => {
            if let Some(picker) = PICKER.with_borrow_mut(Option::take) {
                DeleteObject(picker.body_font as HGDIOBJ);
                DeleteObject(picker.title_font as HGDIOBJ);
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::preview;

    #[test]
    fn previews_first_nonempty_line_without_changing_content() {
        assert_eq!(
            preview("\r\n　\r\n  第三組 🌻  \r\n尾端").as_deref(),
            Some("第三組 🌻")
        );
        assert_eq!(preview("　\n\t"), None);
        let long = "繁".repeat(39);
        assert_eq!(preview(&long).unwrap(), format!("{}…", "繁".repeat(38)));
    }
}
