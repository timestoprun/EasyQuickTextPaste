use std::{mem::size_of, ptr, thread, time::Duration};

use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardOwner, GetClipboardSequenceNumber,
            OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
            SendInput, VK_1, VK_9, VK_CONTROL, VK_DOWN, VK_LWIN, VK_MENU, VK_NUMPAD1, VK_NUMPAD9,
            VK_RETURN, VK_RWIN, VK_SHIFT, VK_UP, VK_V,
        },
        WindowsAndMessaging::{
            GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
            SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, SetForegroundWindow, WM_NULL,
        },
    },
};

/// Save both the top-level window and, where Windows exposes it, its focused control.
#[derive(Clone, Copy)]
pub struct PasteTarget {
    window: HWND,
    focus: HWND,
    thread_id: u32,
    process_id: u32,
}

pub fn capture_target() -> Option<PasteTarget> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let mut process_id = 0;
    let thread_id = unsafe { GetWindowThreadProcessId(window, &mut process_id) };
    let focus = focused_control(thread_id).unwrap_or(ptr::null_mut());
    if thread_id == 0 || unsafe { GetForegroundWindow() } != window {
        return None;
    }
    Some(PasteTarget {
        window,
        focus,
        thread_id,
        process_id,
    })
}

fn focused_control(thread_id: u32) -> Option<HWND> {
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    (unsafe { GetGUIThreadInfo(thread_id, &mut gui) } != 0).then_some(gui.hwndFocus)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipboardError {
    Busy,
    WriteFailed,
}

struct GlobalBlock(HGLOBAL);

impl Drop for GlobalBlock {
    fn drop(&mut self) {
        unsafe { GlobalFree(self.0) };
    }
}

struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open(owner: HWND) -> Result<Self, ClipboardError> {
        const ATTEMPTS: usize = 5;
        for attempt in 0..ATTEMPTS {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
            if attempt + 1 < ATTEMPTS {
                thread::sleep(Duration::from_millis(15));
            }
        }
        Err(ClipboardError::Busy)
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

pub fn copy_text(owner: HWND, text: &str) -> Result<u32, ClipboardError> {
    if owner.is_null() {
        return Err(ClipboardError::WriteFailed);
    }
    let utf16 = clipboard_units(text).ok_or(ClipboardError::WriteFailed)?;
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, utf16.len() * size_of::<u16>()) };
    if memory.is_null() {
        return Err(ClipboardError::WriteFailed);
    }
    let block = GlobalBlock(memory);
    let destination = unsafe { GlobalLock(block.0) }.cast::<u16>();
    if destination.is_null() {
        return Err(ClipboardError::WriteFailed);
    }
    // The handle owns this allocation until SetClipboardData transfers it to Windows.
    unsafe {
        ptr::copy_nonoverlapping(utf16.as_ptr(), destination, utf16.len());
        GlobalUnlock(block.0);
    }

    let clipboard = OpenClipboardGuard::open(owner)?;
    if unsafe { EmptyClipboard() } == 0
        || unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), block.0) }.is_null()
    {
        return Err(ClipboardError::WriteFailed);
    }
    std::mem::forget(block);
    drop(clipboard);
    let sequence = unsafe { GetClipboardSequenceNumber() };
    if unsafe { GetClipboardOwner() } != owner {
        return Err(ClipboardError::WriteFailed);
    }
    Ok(sequence)
}

fn clipboard_units(text: &str) -> Option<Vec<u16>> {
    const CR: u16 = b'\r' as u16;
    const LF: u16 = b'\n' as u16;

    let mut output = Vec::with_capacity(text.len().saturating_add(1));
    let mut units = text.encode_utf16().peekable();
    while let Some(unit) = units.next() {
        match unit {
            0 => return None,
            CR | LF => {
                if unit == CR && units.peek() == Some(&LF) {
                    units.next();
                }
                output.extend([CR, LF]);
            }
            _ => output.push(unit),
        }
    }
    output.push(0);
    Some(output)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PasteOutcome {
    Sent,
    WaitingForKeyRelease,
    ManualPaste,
    ClipboardChanged,
}

pub fn paste_into(
    target: PasteTarget,
    chooser: HWND,
    hotkey_vk: u32,
    clipboard_sequence: u32,
) -> PasteOutcome {
    if unsafe { GetClipboardSequenceNumber() } != clipboard_sequence {
        return PasteOutcome::ClipboardChanged;
    }

    let foreground = unsafe { GetForegroundWindow() };
    if foreground != target.window && foreground != chooser && !foreground.is_null() {
        return PasteOutcome::ManualPaste;
    }
    if paste_keys_down(hotkey_vk) {
        return PasteOutcome::WaitingForKeyRelease;
    }

    let mut process_id = 0;
    let thread_id = unsafe { GetWindowThreadProcessId(target.window, &mut process_id) };
    if thread_id != target.thread_id || process_id != target.process_id {
        return PasteOutcome::ManualPaste;
    }
    if foreground != target.window && !restore_foreground(target.window) {
        return PasteOutcome::ManualPaste;
    }
    if !target.focus.is_null() && focused_control(thread_id) != Some(target.focus) {
        return PasteOutcome::ManualPaste;
    }
    if unsafe { GetClipboardSequenceNumber() } != clipboard_sequence {
        return PasteOutcome::ClipboardChanged;
    }
    if paste_keys_down(hotkey_vk) {
        return PasteOutcome::WaitingForKeyRelease;
    }
    if unsafe { GetForegroundWindow() } != target.window {
        return PasteOutcome::ManualPaste;
    }

    send_ctrl_v()
}

fn restore_foreground(window: HWND) -> bool {
    if unsafe { SetForegroundWindow(window) } == 0 {
        return false;
    }
    // Activation belongs to the target's thread and can complete asynchronously.
    // A bounded WM_NULL wait lets it finish before any keyboard events are sent.
    (unsafe {
        SendMessageTimeoutW(
            window,
            WM_NULL,
            0,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            100,
            ptr::null_mut(),
        )
    }) != 0
}

fn paste_keys_down(hotkey_vk: u32) -> bool {
    let is_down = |key| unsafe { GetAsyncKeyState(key) < 0 };
    is_down(hotkey_vk as i32)
        || [
            VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_V, VK_RETURN, VK_UP, VK_DOWN,
        ]
        .into_iter()
        .chain(VK_1..=VK_9)
        .chain(VK_NUMPAD1..=VK_NUMPAD9)
        .any(|key| is_down(i32::from(key)))
}

fn send_ctrl_v() -> PasteOutcome {
    let input = [
        keyboard_input(VK_CONTROL, 0),
        keyboard_input(VK_V, 0),
        keyboard_input(VK_V, KEYEVENTF_KEYUP),
        keyboard_input(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let input_size = size_of::<INPUT>() as i32;
    let sent = unsafe { SendInput(input.len() as u32, input.as_ptr(), input_size) };
    // If Windows accepted only part of the sequence, release the pressed keys.
    // Never send the V press a second time as the target may already have pasted.
    let releases = match sent {
        1 | 3 => &input[3..],
        2 => &input[2..],
        _ => &[],
    };
    if !releases.is_empty() {
        unsafe { SendInput(releases.len() as u32, releases.as_ptr(), input_size) };
    }
    if sent >= 2 {
        PasteOutcome::Sent
    } else {
        PasteOutcome::ManualPaste
    }
}

fn keyboard_input(key: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::clipboard_units;

    #[test]
    fn clipboard_keeps_text_and_normalizes_line_breaks() {
        let expected = " \t中文😀\r\n\r\nabc\r\n終\r\n\0"
            .encode_utf16()
            .collect::<Vec<_>>();
        assert_eq!(clipboard_units(" \t中文😀\r\n\nabc\r終\n"), Some(expected));
        assert_eq!(clipboard_units("before\0after"), None);
    }
}
