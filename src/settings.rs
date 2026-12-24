//! DNS 列表管理窗口：增加、修改、删除、排序，并保存到本地。

use std::cell::Cell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::app::{
    ENTRIES, WM_ENTRIES_CHANGED, control, create_ui_font, get_text, load_app_icon, send, set_text,
    wide,
};
use crate::dns::{self, Entry};
use crate::store;

const ID_LIST: i32 = 201;
const ID_ADD: i32 = 202;
const ID_SAVE: i32 = 203;
const ID_DELETE: i32 = 204;
const ID_UP: i32 = 205;
const ID_DOWN: i32 = 206;
const ID_RESET: i32 = 207;

const CLIENT_W: i32 = 380;
const CLIENT_H: i32 = 324;

const BUTTON_SPECS: [(i32, &str, i32, i32); 6] = [
    (ID_ADD, "添加", 8, 56),
    (ID_SAVE, "保存修改", 68, 64),
    (ID_DELETE, "删除", 136, 52),
    (ID_UP, "上移", 208, 44),
    (ID_DOWN, "下移", 256, 44),
    (ID_RESET, "默认", 324, 48),
];

const COLUMN_SPECS: [(&str, i32); 3] = [("名称", 116), ("DNS 1", 110), ("DNS 2", 110)];

#[derive(Clone, Copy)]
struct Handles {
    window: HWND,
    owner: HWND,
    list: HWND,
    labels: [HWND; 3],
    name: HWND,
    dns1: HWND,
    dns2: HWND,
    buttons: [HWND; 6],
    status: HWND,
}

thread_local! {
    static STATE: Cell<Option<Handles>> = const { Cell::new(None) };
    static FONT: Cell<usize> = const { Cell::new(0) };
}

fn state() -> Option<Handles> {
    STATE.with(Cell::get)
}

/// 让设置窗口内的键盘消息（Tab 切换、Esc 关闭等）在设置窗口内处理。
pub fn dialog_for(main: HWND, message: &MSG) -> HWND {
    if let Some(state) = state() {
        // 安全性：仅比较本进程窗口句柄。
        if message.hwnd == state.window || unsafe { IsChild(state.window, message.hwnd) } != 0 {
            return state.window;
        }
    }
    main
}

pub fn open(owner: HWND) {
    if let Some(state) = state() {
        // 安全性：窗口句柄有效。
        unsafe { SetForegroundWindow(state.window) };
        return;
    }
    // 安全性：标准窗口创建。
    unsafe {
        let instance = GetModuleHandleW(null());
        let class_name = w!("DnsJumperList");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: load_app_icon(false),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as _,
            lpszMenuName: null(),
            lpszClassName: class_name,
            hIconSm: load_app_icon(true),
        };
        RegisterClassExW(&raw const class);

        let dpi = GetDpiForWindow(owner).max(96) as i32;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: CLIENT_W * dpi / 96,
            bottom: CLIENT_H * dpi / 96,
        };
        AdjustWindowRectExForDpi(&raw mut rect, style, 0, 0, dpi as u32);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        let mut parent: RECT = std::mem::zeroed();
        GetWindowRect(owner, &raw mut parent);
        let mut x = parent.left + (parent.right - parent.left - width) / 2;
        let mut y = parent.top + (parent.bottom - parent.top - height) / 2;

        // 将坐标限制在当前显示器工作区内，避免主窗口靠边时设置窗超出屏幕。
        let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &raw mut info) != 0 {
            let work = info.rcWork;
            let max_x = (work.right - width).max(work.left);
            let max_y = (work.bottom - height).max(work.top);
            x = x.clamp(work.left, max_x);
            y = y.clamp(work.top, max_y);
        }

        let hwnd = CreateWindowExW(
            0,
            class_name,
            w!("DNS 列表管理"),
            style,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            instance,
            owner as *const _,
        );
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOWNORMAL);
        }
    }
}

fn set_status(text: &str) {
    if let Some(state) = state() {
        set_text(state.status, text);
    }
}

unsafe fn create_controls(hwnd: HWND, owner: HWND) {
    const TAB: u32 = WS_TABSTOP;
    const PUSH: u32 = BS_PUSHBUTTON as u32 | TAB;
    const EDIT: u32 = ES_AUTOHSCROLL as u32 | TAB;

    // 安全性：以下均为标准系统控件创建。
    let handles = unsafe {
        let list = control(
            hwnd,
            w!("SysListView32"),
            "",
            LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | TAB,
            WS_EX_CLIENTEDGE,
            ID_LIST,
        );
        let labels = [
            control(hwnd, w!("STATIC"), "名称", 0, 0, 0),
            control(hwnd, w!("STATIC"), "DNS 1", 0, 0, 0),
            control(hwnd, w!("STATIC"), "DNS 2", 0, 0, 0),
        ];
        let name = control(hwnd, w!("EDIT"), "", EDIT, WS_EX_CLIENTEDGE, 0);
        let dns1 = control(hwnd, w!("EDIT"), "", EDIT, WS_EX_CLIENTEDGE, 0);
        let dns2 = control(hwnd, w!("EDIT"), "", EDIT, WS_EX_CLIENTEDGE, 0);
        let buttons =
            BUTTON_SPECS.map(|(id, text, _, _)| control(hwnd, w!("BUTTON"), text, PUSH, 0, id));
        let status = control(hwnd, w!("STATIC"), "", 0x4000, 0, 0);

        send(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES) as LPARAM,
        );
        for (index, (title, _)) in COLUMN_SPECS.iter().enumerate() {
            let mut text = wide(title);
            let mut column: LVCOLUMNW = std::mem::zeroed();
            column.mask = LVCF_TEXT | LVCF_WIDTH;
            column.cx = 100;
            column.pszText = text.as_mut_ptr();
            send(list, LVM_INSERTCOLUMNW, index, &raw const column as LPARAM);
        }

        Handles {
            window: hwnd,
            owner,
            list,
            labels,
            name,
            dns1,
            dns2,
            buttons,
            status,
        }
    };

    STATE.with(|cell| cell.set(Some(handles)));
    layout(hwnd);
    refill(0);
}

fn layout(hwnd: HWND) {
    let Some(state) = state() else { return };
    // 安全性：仅布局本进程控件并管理本窗口独立字体句柄。
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let s = |value: i32| value * dpi / 96;

        MoveWindow(state.list, s(8), s(8), s(364), s(176), 1);
        for (index, label) in state.labels.iter().enumerate() {
            MoveWindow(*label, s(8), s(194 + 26 * index as i32), s(50), s(18), 1);
        }
        MoveWindow(state.name, s(60), s(190), s(312), s(23), 1);
        MoveWindow(state.dns1, s(60), s(216), s(312), s(23), 1);
        MoveWindow(state.dns2, s(60), s(242), s(312), s(23), 1);
        for (button, (_, _, x, width)) in state.buttons.iter().zip(BUTTON_SPECS.iter()) {
            MoveWindow(*button, s(*x), s(272), s(*width), s(24), 1);
        }
        MoveWindow(state.status, s(8), s(302), s(364), s(16), 1);

        let font = create_ui_font(dpi);
        let old = FONT.with(|cell| cell.replace(font));
        let mut all = vec![state.list, state.name, state.dns1, state.dns2, state.status];
        all.extend(state.labels);
        all.extend(state.buttons);
        for control in all {
            SendMessageW(control, WM_SETFONT, font, 1);
        }
        if old != 0 {
            DeleteObject(old as _);
        }

        for (index, (_, width)) in COLUMN_SPECS.iter().enumerate() {
            send(state.list, LVM_SETCOLUMNWIDTH, index, s(*width) as LPARAM);
        }
    }
}

fn set_cell(list: HWND, row: usize, column: i32, text: &str) {
    let mut buffer = wide(text);
    // 安全性：LVITEMW 仅在调用期间被读取，文本缓冲区有效。
    unsafe {
        let mut item: LVITEMW = std::mem::zeroed();
        item.mask = LVIF_TEXT;
        item.iItem = row as i32;
        item.iSubItem = column;
        item.pszText = buffer.as_mut_ptr();
        if column == 0 {
            send(list, LVM_INSERTITEMW, 0, &raw const item as LPARAM);
        } else {
            send(list, LVM_SETITEMTEXTW, row, &raw const item as LPARAM);
        }
    }
}

fn refill(select: usize) {
    let Some(state) = state() else { return };
    send(state.list, LVM_DELETEALLITEMS, 0, 0);
    let count = ENTRIES.with(|cell| {
        let entries = cell.borrow();
        for (row, entry) in entries.iter().enumerate() {
            set_cell(state.list, row, 0, &entry.name);
            set_cell(state.list, row, 1, &entry.dns1);
            set_cell(state.list, row, 2, &entry.dns2);
        }
        entries.len()
    });
    if count > 0 {
        select_row(select.min(count - 1));
    } else {
        set_text(state.name, "");
        set_text(state.dns1, "");
        set_text(state.dns2, "");
    }
}

fn select_row(row: usize) {
    let Some(state) = state() else { return };
    // 安全性：LVITEMW 仅在调用期间被读取。
    unsafe {
        let mut item: LVITEMW = std::mem::zeroed();
        item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        item.state = LVIS_SELECTED | LVIS_FOCUSED;
        send(state.list, LVM_SETITEMSTATE, row, &raw const item as LPARAM);
        send(state.list, LVM_ENSUREVISIBLE, row, 0);
    }
}

fn selected_row() -> Option<usize> {
    let state = state()?;
    let row = send(
        state.list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_SELECTED as LPARAM,
    );
    usize::try_from(row).ok()
}

fn load_row_into_edits() {
    let Some(state) = state() else { return };
    let Some(row) = selected_row() else { return };
    if let Some(entry) = ENTRIES.with(|cell| cell.borrow().get(row).cloned()) {
        set_text(state.name, &entry.name);
        set_text(state.dns1, &entry.dns1);
        set_text(state.dns2, &entry.dns2);
    }
}

fn read_form() -> Result<Entry, String> {
    let state = state().ok_or_else(|| "窗口未就绪。".to_owned())?;
    let entry = Entry {
        name: get_text(state.name).trim().replace(['\t', '\r', '\n'], " "),
        dns1: get_text(state.dns1).trim().to_owned(),
        dns2: get_text(state.dns2).trim().to_owned(),
    };
    if entry.name.is_empty() {
        return Err("请填写 DNS 服务器名称。".to_owned());
    }
    if entry.dns1.is_empty() {
        return Err("请填写第一个 DNS 服务器地址。".to_owned());
    }
    dns::parse_servers(&entry.dns1, &entry.dns2)?;
    Ok(entry)
}

fn commit(select: usize) {
    let Some(state) = state() else { return };
    let saved = ENTRIES.with(|cell| store::save(&cell.borrow()));
    refill(select);
    // 安全性：向主窗口投递通知消息。
    unsafe { PostMessageW(state.owner, WM_ENTRIES_CHANGED, 0, 0) };
    match saved {
        Ok(()) => set_status("已保存。"),
        Err(error) => set_status(&error),
    }
}

fn on_command(id: i32) {
    let count = ENTRIES.with(|cell| cell.borrow().len());
    match id {
        IDCANCEL => {
            if let Some(state) = state() {
                // 安全性：销毁当前设置窗口。
                unsafe { DestroyWindow(state.window) };
            }
        }
        ID_ADD => match read_form() {
            Ok(entry) => {
                ENTRIES.with(|cell| cell.borrow_mut().push(entry));
                commit(count);
            }
            Err(error) => message(&error),
        },
        ID_SAVE => {
            let Some(row) = selected_row() else {
                return message("请先在列表中选择一项。");
            };
            match read_form() {
                Ok(entry) => {
                    ENTRIES.with(|cell| cell.borrow_mut()[row] = entry);
                    commit(row);
                }
                Err(error) => message(&error),
            }
        }
        ID_DELETE => {
            let Some(row) = selected_row() else {
                return message("请先在列表中选择一项。");
            };
            if count <= 1 {
                return message("至少需要保留一个 DNS 服务器。");
            }
            ENTRIES.with(|cell| cell.borrow_mut().remove(row));
            commit(row);
        }
        ID_UP | ID_DOWN => {
            let Some(row) = selected_row() else { return };
            let target = if id == ID_UP {
                row.checked_sub(1)
            } else {
                (row + 1 < count).then_some(row + 1)
            };
            if let Some(target) = target {
                ENTRIES.with(|cell| cell.borrow_mut().swap(row, target));
                commit(target);
            }
        }
        ID_RESET => {
            // 安全性：标准消息框。
            let answer = unsafe {
                MessageBoxW(
                    state().map_or(null_mut(), |s| s.window),
                    w!("用默认列表替换当前全部 DNS 服务器？"),
                    w!("DNS Jumper"),
                    MB_YESNO | MB_ICONQUESTION,
                )
            };
            if answer == IDYES {
                ENTRIES.with(|cell| *cell.borrow_mut() = dns::defaults());
                commit(0);
            }
        }
        _ => {}
    }
}

fn message(text: &str) {
    let text = wide(text);
    // 安全性：以 NUL 结尾的宽字符串。
    unsafe {
        MessageBoxW(
            state().map_or(null_mut(), |s| s.window),
            text.as_ptr(),
            w!("DNS Jumper"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // 安全性：窗口过程由系统在 UI 线程调用，指针参数遵循对应消息约定。
    unsafe {
        match msg {
            WM_CREATE => {
                let create = &*(lparam as *const CREATESTRUCTW);
                create_controls(hwnd, create.lpCreateParams as HWND);
                0
            }
            WM_COMMAND => {
                on_command((wparam & 0xffff) as i32);
                0
            }
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.code == LVN_ITEMCHANGED {
                    let info = &*(lparam as *const NMLISTVIEW);
                    if info.uChanged & LVIF_STATE != 0 && info.uNewState & LVIS_SELECTED != 0 {
                        load_row_into_edits();
                    }
                }
                0
            }
            WM_DPICHANGED => {
                let rect = &*(lparam as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                layout(hwnd);
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let font = FONT.with(|cell| cell.replace(0));
                if font != 0 {
                    DeleteObject(font as _);
                }
                STATE.with(|cell| cell.set(None));
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
