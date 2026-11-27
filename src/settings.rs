use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_WINDOW, CreateFontW, DEFAULT_CHARSET, DeleteObject, GetMonitorInfoW, HFONT,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, EM_GETLINECOUNT, EM_SETLIMITTEXT, HKM_GETHOTKEY, HKM_SETHOTKEY,
    HOTKEY_CLASSW, HOTKEYF_ALT, HOTKEYF_CONTROL, HOTKEYF_SHIFT, ICC_HOTKEY_CLASS,
    INITCOMMONCONTROLSEX, InitCommonControlsEx, SetScrollInfo,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_SHIFT, SetFocus, VK_CONTROL, VK_ESCAPE, VK_MENU,
    VK_RETURN, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{Config, Hotkey, Language};

const SETTINGS_CLASS: *const u16 = windows_sys::w!("QuickTextPaste.Settings");
const GROUPS_CLASS: *const u16 = windows_sys::w!("QuickTextPaste.Groups");
const ID_ADD: u16 = 100;
const ID_SAVE: u16 = 101;
const ID_CANCEL: u16 = 102;
const ID_RESET: u16 = 103;
const ID_LANGUAGE: u16 = 104;
const ID_STARTUP: u16 = 105;
const FONT_WEIGHT: i32 = 400;
const GROUP_HEIGHT: i32 = 118;

thread_local! {
    static OPEN_SETTINGS: RefCell<Option<Rc<SettingsWindow>>> = const { RefCell::new(None) };
}

struct Group {
    label: HWND,
    edit: HWND,
}

struct SettingsWindow {
    window: HWND,
    owner: HWND,
    instance: HINSTANCE,
    language: Language,
    dpi: Cell<u32>,
    font: Cell<HFONT>,
    hotkey_label: HWND,
    hotkey: HWND,
    reset: HWND,
    language_label: HWND,
    language_select: HWND,
    startup: HWND,
    groups_label: HWND,
    add: HWND,
    viewport: HWND,
    empty: HWND,
    cancel: HWND,
    save: HWND,
    groups: RefCell<Vec<Group>>,
    scroll: Cell<i32>,
    wheel_remainder: Cell<i32>,
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.font.get()) };
    }
}

pub fn register(instance: HINSTANCE) -> io::Result<()> {
    let controls = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_HOTKEY_CLASS,
    };
    unsafe {
        if InitCommonControlsEx(&controls) == 0 {
            return Err(io::Error::last_os_error());
        }
        let classes: [(*const u16, WNDPROC); 2] = [
            (SETTINGS_CLASS, Some(settings_proc)),
            (GROUPS_CLASS, Some(groups_proc)),
        ];
        for (class, proc) in classes {
            let definition = WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as _,
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassW(&definition) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

pub fn open(owner: HWND, instance: HINSTANCE, current: &Config) -> io::Result<HWND> {
    if let Some(settings) = active_settings() {
        unsafe {
            ShowWindow(settings.window, SW_RESTORE);
            SetForegroundWindow(settings.window);
        }
        return Ok(settings.window);
    }

    let title = wide(settings_title(current.language));
    let mut cursor = POINT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetCursorPos(&mut cursor);
        GetMonitorInfoW(
            MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        );
    }
    let (x, y) = if monitor.rcWork.right > monitor.rcWork.left {
        (monitor.rcWork.left + 32, monitor.rcWork.top + 32)
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT)
    };
    let window = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_CONTROLPARENT,
            SETTINGS_CLASS,
            title.as_ptr(),
            WS_OVERLAPPED
                | WS_CAPTION
                | WS_SYSMENU
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_CLIPCHILDREN,
            x,
            y,
            scale(590, GetDpiForSystem().max(96)),
            scale(600, GetDpiForSystem().max(96)),
            owner,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    let result = SettingsWindow::create(window, owner, instance, current);
    let settings = match result {
        Ok(settings) => Rc::new(settings),
        Err(error) => {
            unsafe { DestroyWindow(window) };
            return Err(error);
        }
    };
    OPEN_SETTINGS.set(Some(Rc::clone(&settings)));
    settings.center(monitor.rcWork);
    settings.layout();
    unsafe {
        ShowWindow(window, SW_SHOWNORMAL);
        SetForegroundWindow(window);
        SetFocus(settings.add);
    }
    Ok(window)
}

fn active_settings() -> Option<Rc<SettingsWindow>> {
    OPEN_SETTINGS.with(|slot| slot.borrow().clone())
}

pub fn active_window() -> HWND {
    active_settings().map_or(null_mut(), |settings| settings.window)
}

pub fn handle_keyboard(message: &MSG) -> bool {
    let Some(settings) = active_settings() else {
        return false;
    };
    if message.hwnd != settings.window && unsafe { IsChild(settings.window, message.hwnd) } == 0 {
        return false;
    }
    if message.message == WM_KEYDOWN && message.wParam == VK_ESCAPE as usize {
        // Let the input method dismiss composition without closing the editor.
        if settings.is_group_edit(message.hwnd)
            || unsafe { SendMessageW(settings.language_select, CB_GETDROPPEDSTATE, 0, 0) != 0 }
        {
            return false;
        }
        unsafe { PostMessageW(settings.window, WM_CLOSE, 0, 0) };
        return true;
    }
    if message.message == WM_MOUSEWHEEL
        && message.hwnd != settings.language_select
        && settings.should_scroll_groups(message.hwnd)
    {
        settings.scroll_wheel(message.wParam);
        return true;
    }
    if message.hwnd == settings.language_select
        && message.message == WM_KEYDOWN
        && message.wParam == usize::from(VK_RETURN)
        && unsafe { SendMessageW(settings.language_select, CB_GETDROPPEDSTATE, 0, 0) != 0 }
    {
        return false;
    }
    // Let the capture control see key presses such as Ctrl+Enter before dialog navigation.
    if message.hwnd == settings.hotkey
        && matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN)
        && (message.wParam != usize::from(VK_TAB)
            || unsafe {
                GetKeyState(i32::from(VK_CONTROL)) < 0 || GetKeyState(i32::from(VK_MENU)) < 0
            })
    {
        return false;
    }
    let mut message = *message;
    unsafe { IsDialogMessageW(settings.window, &mut message) != 0 }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn settings_title(language: Language) -> &'static str {
    language.text("EasyQuickTextPaste 設定", "EasyQuickTextPaste Settings")
}

fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn new_font(dpi: u32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale(16, dpi),
            0,
            0,
            0,
            FONT_WEIGHT,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            0,
            0,
            windows_sys::w!("Microsoft JhengHei UI"),
        )
    }
}

fn child(
    parent: HWND,
    instance: HINSTANCE,
    class: *const u16,
    text: &str,
    style: u32,
    extended: u32,
    id: u16,
) -> io::Result<HWND> {
    let text = wide(text);
    let handle = unsafe {
        CreateWindowExW(
            extended,
            class,
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            parent,
            id as usize as _,
            instance,
            null(),
        )
    };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        SetWindowPos(
            handle,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
        );
    }
    Ok(handle)
}

impl SettingsWindow {
    fn create(
        window: HWND,
        owner: HWND,
        instance: HINSTANCE,
        current: &Config,
    ) -> io::Result<Self> {
        let label = |text: &str| child(window, instance, windows_sys::w!("STATIC"), text, 0, 0, 0);
        let button = |text: &str, id, style| {
            child(
                window,
                instance,
                windows_sys::w!("BUTTON"),
                text,
                WS_TABSTOP | style,
                0,
                id,
            )
        };
        let language = current.language;
        let hotkey_label = label(language.text("叫出選單的快捷鍵", "Keyboard shortcut"))?;
        let hotkey = child(
            window,
            instance,
            HOTKEY_CLASSW,
            "",
            WS_TABSTOP,
            WS_EX_CLIENTEDGE,
            0,
        )?;
        let reset = button(
            language.text("恢復預設", "Reset shortcut"),
            ID_RESET,
            BS_PUSHBUTTON as u32,
        )?;
        let language_label = label(language.text("顯示語言", "Language"))?;
        let language_select = child(
            window,
            instance,
            windows_sys::w!("COMBOBOX"),
            "",
            WS_TABSTOP | CBS_DROPDOWNLIST as u32,
            0,
            ID_LANGUAGE,
        )?;
        let startup = button(
            language.text("登入 Windows 時自動啟動", "Start with Windows"),
            ID_STARTUP,
            BS_AUTOCHECKBOX as u32,
        )?;
        unsafe {
            for option in [windows_sys::w!("繁體中文"), windows_sys::w!("English")] {
                if SendMessageW(language_select, CB_ADDSTRING, 0, option as LPARAM) < 0 {
                    return Err(io::Error::other("Unable to populate the language selector"));
                }
            }
            let selected = match language {
                Language::TraditionalChinese => 0,
                Language::English => 1,
            };
            SendMessageW(language_select, CB_SETCURSEL, selected, 0);
            SendMessageW(
                startup,
                BM_SETCHECK,
                if current.start_with_windows {
                    BST_CHECKED
                } else {
                    BST_UNCHECKED
                } as WPARAM,
                0,
            );
        }
        let groups_label = label(language.text("常用文字組", "Text groups"))?;
        let add = button(
            language.text("＋ 新增文字組", "+ Add text group"),
            ID_ADD,
            BS_PUSHBUTTON as u32,
        )?;
        let viewport = child(
            window,
            instance,
            GROUPS_CLASS,
            "",
            WS_VSCROLL | WS_CLIPCHILDREN,
            WS_EX_CONTROLPARENT | WS_EX_CLIENTEDGE,
            0,
        )?;
        let empty = child(
            viewport,
            instance,
            windows_sys::w!("STATIC"),
            language.text(
                "按「＋ 新增文字組」加入第一組。",
                "Select Add text group to create your first group.",
            ),
            0,
            0,
            0,
        )?;
        let cancel = button(
            language.text("取消", "Cancel"),
            ID_CANCEL,
            BS_PUSHBUTTON as u32,
        )?;
        let save = button(
            language.text("儲存", "Save"),
            ID_SAVE,
            BS_DEFPUSHBUTTON as u32,
        )?;
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        let settings = Self {
            window,
            owner,
            instance,
            language,
            dpi: Cell::new(dpi),
            font: Cell::new(new_font(dpi)),
            hotkey_label,
            hotkey,
            reset,
            language_label,
            language_select,
            startup,
            groups_label,
            add,
            viewport,
            empty,
            cancel,
            save,
            groups: RefCell::new(Vec::new()),
            scroll: Cell::new(0),
            wheel_remainder: Cell::new(0),
        };
        settings.set_hotkey(current.hotkey);
        for text in &current.groups {
            settings.append(text)?;
        }
        settings.apply_font();
        Ok(settings)
    }

    fn size(&self, value: i32) -> i32 {
        scale(value, self.dpi.get())
    }

    fn center(&self, work: RECT) {
        if work.right <= work.left || work.bottom <= work.top {
            return;
        }
        let width = self.size(590).min(work.right - work.left);
        let height = self.size(600).min(work.bottom - work.top);
        unsafe {
            SetWindowPos(
                self.window,
                null_mut(),
                work.left + (work.right - work.left - width) / 2,
                work.top + (work.bottom - work.top - height) / 2,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn apply_font(&self) {
        let font = self.font.get() as WPARAM;
        let controls = [
            self.hotkey_label,
            self.hotkey,
            self.reset,
            self.language_label,
            self.language_select,
            self.startup,
            self.groups_label,
            self.add,
            self.empty,
            self.cancel,
            self.save,
        ];
        let groups = self.groups.borrow();
        for handle in controls
            .into_iter()
            .chain(groups.iter().flat_map(|group| [group.label, group.edit]))
        {
            unsafe { SendMessageW(handle, WM_SETFONT, font, 1) };
        }
    }

    fn append(&self, text: &str) -> io::Result<HWND> {
        let number = self.groups.borrow().len() + 1;
        let group_name = match self.language {
            Language::TraditionalChinese => format!("第 {number} 組"),
            Language::English => format!("Group {number}"),
        };
        let label = child(
            self.viewport,
            self.instance,
            windows_sys::w!("STATIC"),
            &group_name,
            0,
            0,
            0,
        )?;
        let edit = child(
            self.viewport,
            self.instance,
            windows_sys::w!("EDIT"),
            "",
            WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            WS_EX_CLIENTEDGE,
            0,
        );
        let edit = match edit {
            Ok(edit) => edit,
            Err(error) => {
                unsafe { DestroyWindow(label) };
                return Err(error);
            }
        };
        let text = wide(
            &text
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r\n"),
        );
        unsafe {
            SendMessageW(edit, EM_SETLIMITTEXT, 0x7FFF_FFFE, 0);
            if SetWindowTextW(edit, text.as_ptr()) == 0 {
                let error = io::Error::last_os_error();
                DestroyWindow(edit);
                DestroyWindow(label);
                return Err(error);
            }
            SendMessageW(label, WM_SETFONT, self.font.get() as WPARAM, 1);
            SendMessageW(edit, WM_SETFONT, self.font.get() as WPARAM, 1);
        }
        self.groups.borrow_mut().push(Group { label, edit });
        Ok(edit)
    }

    fn set_hotkey(&self, hotkey: Hotkey) {
        let mut flags = 0;
        if hotkey.modifiers & MOD_CONTROL != 0 {
            flags |= HOTKEYF_CONTROL;
        }
        if hotkey.modifiers & MOD_ALT != 0 {
            flags |= HOTKEYF_ALT;
        }
        if hotkey.modifiers & MOD_SHIFT != 0 {
            flags |= HOTKEYF_SHIFT;
        }
        let packed = (hotkey.key & 0xFF) | (flags << 8);
        unsafe { SendMessageW(self.hotkey, HKM_SETHOTKEY, packed as usize, 0) };
    }

    fn get_hotkey(&self) -> Hotkey {
        let packed = unsafe { SendMessageW(self.hotkey, HKM_GETHOTKEY, 0, 0) } as u32;
        let flags = (packed >> 8) & 0xFF;
        let mut modifiers = 0;
        if flags & HOTKEYF_CONTROL != 0 {
            modifiers |= MOD_CONTROL;
        }
        if flags & HOTKEYF_ALT != 0 {
            modifiers |= MOD_ALT;
        }
        if flags & HOTKEYF_SHIFT != 0 {
            modifiers |= MOD_SHIFT;
        }
        Hotkey {
            modifiers,
            key: packed & 0xFF,
        }
    }

    fn layout(&self) {
        let mut client = RECT::default();
        unsafe { GetClientRect(self.window, &mut client) };
        let s = |value| self.size(value);
        let width = client.right;
        let height = client.bottom;
        let padding = s(20);
        let place = |handle, x, y, w: i32, h: i32| {
            unsafe { MoveWindow(handle, x, y, w.max(0), h.max(0), 1) };
        };
        place(self.hotkey_label, padding, s(26), s(152), s(24));
        place(
            self.hotkey,
            s(174),
            s(20),
            (width - s(322)).min(s(240)),
            s(32),
        );
        place(self.reset, width - s(142), s(20), s(122), s(32));
        place(self.language_label, padding, s(70), s(152), s(24));
        place(self.language_select, s(174), s(65), s(138), s(120));
        place(self.startup, s(327), s(64), width - s(347), s(30));
        place(self.groups_label, padding, s(124), s(180), s(24));
        place(self.add, width - s(174), s(114), s(154), s(34));
        place(
            self.viewport,
            padding,
            s(161),
            width - padding * 2,
            height - s(229),
        );
        place(self.cancel, width - s(218), height - s(50), s(90), s(32));
        place(self.save, width - s(116), height - s(50), s(96), s(32));
        self.layout_groups(self.scroll.get());
    }

    fn layout_groups(&self, desired_scroll: i32) {
        let mut area = RECT::default();
        unsafe { GetClientRect(self.viewport, &mut area) };
        let padding = self.size(12);
        let groups = self.groups.borrow();
        let count = groups.len() as i32;
        let spacing = self.size(GROUP_HEIGHT);
        let content = padding
            .saturating_mul(2)
            .saturating_add(count.saturating_mul(spacing));
        let scroll = desired_scroll.clamp(0, (content - area.bottom).max(0));
        self.scroll.set(scroll);
        let scroll_info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
            nMin: 0,
            nMax: content.saturating_sub(1),
            nPage: area.bottom.max(0) as u32,
            nPos: scroll,
            nTrackPos: 0,
        };
        let width = (area.right - padding * 2).max(0);
        unsafe {
            SetScrollInfo(self.viewport, SB_VERT, &scroll_info, 1);
            ShowWindow(
                self.empty,
                if groups.is_empty() {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
            MoveWindow(self.empty, padding, padding, width, self.size(25), 1);
            for (index, group) in groups.iter().enumerate() {
                let top = padding + (index as i32).saturating_mul(spacing) - scroll;
                MoveWindow(group.label, padding, top, width, self.size(22), 1);
                MoveWindow(
                    group.edit,
                    padding,
                    top + self.size(23),
                    width,
                    self.size(82),
                    1,
                );
            }
        }
    }

    fn show_group(&self, edit: HWND) {
        let index = self
            .groups
            .borrow()
            .iter()
            .position(|group| group.edit == edit);
        let Some(index) = index else { return };
        let mut area = RECT::default();
        unsafe { GetClientRect(self.viewport, &mut area) };
        let top = self.size(12) + (index as i32).saturating_mul(self.size(GROUP_HEIGHT));
        let bottom = top + self.size(106);
        let current = self.scroll.get();
        if top < current || area.bottom < self.size(106) {
            self.layout_groups(top);
        } else if bottom > current + area.bottom {
            self.layout_groups(bottom - area.bottom);
        }
    }

    fn is_group_edit(&self, target: HWND) -> bool {
        self.groups
            .borrow()
            .iter()
            .any(|group| group.edit == target)
    }

    fn should_scroll_groups(&self, target: HWND) -> bool {
        // With more than four visible lines, leave wheel scrolling to the edit control.
        !self.is_group_edit(target) || unsafe { SendMessageW(target, EM_GETLINECOUNT, 0, 0) } <= 4
    }

    fn scroll_wheel(&self, wparam: WPARAM) {
        let delta = ((wparam >> 16) as u16) as i16 as i32;
        let total = self.wheel_remainder.get() + delta;
        self.wheel_remainder.set(total % 120);
        let movement = total / 120 * self.size(48);
        if movement != 0 {
            self.layout_groups(self.scroll.get() - movement);
        }
    }

    fn scroll_bar(&self, request: i32) {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        unsafe { GetScrollInfo(self.viewport, SB_VERT, &mut info) };
        let position = match request {
            SB_TOP => 0,
            SB_BOTTOM => info.nMax,
            SB_LINEUP => info.nPos - self.size(24),
            SB_LINEDOWN => info.nPos + self.size(24),
            SB_PAGEUP => info.nPos - info.nPage as i32,
            SB_PAGEDOWN => info.nPos + info.nPage as i32,
            SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
            _ => return,
        };
        self.layout_groups(position);
    }

    fn persist(&self) {
        let hotkey = self.get_hotkey();
        if hotkey.key == 0 || hotkey.modifiers & (MOD_CONTROL | MOD_ALT) == 0 {
            self.notify(self.language.text(
                "請選擇包含 Ctrl 或 Alt 的快捷鍵。",
                "Choose a shortcut that includes Ctrl or Alt.",
            ));
            unsafe { SetFocus(self.hotkey) };
            return;
        }
        let edits: Vec<_> = self
            .groups
            .borrow()
            .iter()
            .map(|group| group.edit)
            .collect();
        let groups = edits.into_iter().map(read_edit).collect();
        let language = match unsafe { SendMessageW(self.language_select, CB_GETCURSEL, 0, 0) } {
            0 => Language::TraditionalChinese,
            1 => Language::English,
            _ => self.language,
        };
        let start_with_windows =
            unsafe { SendMessageW(self.startup, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT };
        let candidate = Config {
            groups,
            hotkey,
            language,
            start_with_windows,
        };
        if unsafe { crate::save_settings(self.owner, self.window, &candidate) } {
            unsafe { DestroyWindow(self.window) };
        }
    }

    fn notify(&self, content: &str) {
        let content = wide(content);
        let title = wide(settings_title(self.language));
        unsafe {
            MessageBoxW(
                self.window,
                content.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING,
            )
        };
    }
}

fn read_edit(edit: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(edit);
        let mut buffer = vec![0_u16; length as usize + 1];
        let read = GetWindowTextW(edit, buffer.as_mut_ptr(), length + 1);
        String::from_utf16_lossy(&buffer[..read as usize]).replace("\r\n", "\n")
    }
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(settings) = active_settings().filter(|settings| settings.window == hwnd) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_SIZE => settings.layout(),
        WM_GETMINMAXINFO => {
            let limits = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            limits.ptMinTrackSize.x = settings.size(550);
            limits.ptMinTrackSize.y = settings.size(390);
        }
        WM_DPICHANGED => {
            let dpi = (wparam & 0xFFFF) as u32;
            settings.dpi.set(dpi);
            let old = settings.font.replace(new_font(dpi));
            settings.apply_font();
            let area = unsafe { &*(lparam as *const RECT) };
            unsafe {
                DeleteObject(old);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            settings.layout();
        }
        WM_COMMAND if (wparam >> 16) == BN_CLICKED as usize => match wparam as u16 {
            ID_ADD => match settings.append("") {
                Ok(edit) => {
                    settings.layout_groups(settings.scroll.get());
                    settings.show_group(edit);
                    unsafe { SetFocus(edit) };
                }
                Err(err) => {
                    let message = settings
                        .language
                        .text("無法新增文字組。", "Could not add a text group.");
                    settings.notify(&format!("{message}\n{err}"));
                }
            },
            ID_RESET => settings.set_hotkey(Hotkey::default()),
            ID_SAVE => settings.persist(),
            ID_CANCEL => {
                unsafe { DestroyWindow(hwnd) };
            }
            _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        },
        WM_NCDESTROY => {
            OPEN_SETTINGS.set(None);
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

unsafe extern "system" fn groups_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(settings) = active_settings().filter(|settings| settings.viewport == hwnd) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_VSCROLL => settings.scroll_bar((wparam & 0xFFFF) as i32),
        WM_MOUSEWHEEL => settings.scroll_wheel(wparam),
        WM_COMMAND if wparam >> 16 == EN_SETFOCUS as usize => settings.show_group(lparam as HWND),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}
