//! 原生 Win32 主窗口：布局参考经典 DNS Jumper，仅使用系统标准控件。

use std::cell::{Cell, RefCell};
use std::net::IpAddr;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_BTNFACE, CreateFontW, DeleteObject, EndPaint, GetDC, GetTextExtentPoint32W,
    InvalidateRect, PAINTSTRUCT, ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BCM_SETIMAGELIST, BUTTON_IMAGELIST, BUTTON_IMAGELIST_ALIGN_CENTER, BUTTON_IMAGELIST_ALIGN_LEFT,
    ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES, ICC_WIN95_CLASSES, ILC_COLOR32, ILC_MASK,
    INITCOMMONCONTROLSEX, ImageList_Create, ImageList_Destroy, ImageList_ReplaceIcon,
    InitCommonControlsEx, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW,
    TTM_SETMAXTIPWIDTH, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

use crate::dns::{self, Entry};
use crate::platform::{self, Adapter};
use crate::{settings, store};

const ID_ADAPTER: i32 = 101;
const ID_REFRESH: i32 = 102;
const ID_NETWORK: i32 = 103;
const ID_DNS: i32 = 104;
const ID_CUSTOM: i32 = 105;
const ID_EDIT1: i32 = 107;
const ID_EDIT2: i32 = 108;
const ID_TEST1: i32 = 109;
const ID_TEST2: i32 = 110;
const ID_APPLY: i32 = 111;
const ID_FASTEST: i32 = 112;
const ID_CLEAR: i32 = 113;
const ID_SETTINGS: i32 = 114;

const WM_ADAPTERS: u32 = WM_APP + 1;
const WM_DONE: u32 = WM_APP + 2;
const WM_FASTEST: u32 = WM_APP + 3;
const WM_PROBE: u32 = WM_APP + 4;
pub const WM_ENTRIES_CHANGED: u32 = WM_APP + 10;

const ICON_APPLY: u16 = 101;
const ICON_FASTEST: u16 = 102;
const ICON_CLEAR: u16 = 103;
const ICON_LIST: u16 = 104;
const ICON_REFRESH: u16 = 105;
const ICON_NETWORK: u16 = 106;

const CLIENT_W: i32 = 420;
const CLIENT_H: i32 = 168;

#[derive(Clone, Copy)]
struct Handles {
    label1: HWND,
    adapter: HWND,
    refresh: HWND,
    network: HWND,
    label2: HWND,
    dns: HWND,
    custom: HWND,
    edit1: HWND,
    edit2: HWND,
    test1: HWND,
    test2: HWND,
    apply: HWND,
    fastest: HWND,
    clear: HWND,
    settings: HWND,
    status: HWND,
}

thread_local! {
    static HANDLES: Cell<Option<Handles>> = const { Cell::new(None) };
    static ADAPTERS: RefCell<Vec<Adapter>> = const { RefCell::new(Vec::new()) };
    pub static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static REFRESHING: Cell<bool> = const { Cell::new(false) };
    static FONT: Cell<usize> = const { Cell::new(0) };
    static ICON: Cell<usize> = const { Cell::new(0) };
    static KEEP_STATUS: Cell<bool> = const { Cell::new(false) };
    static PROBE_GEN: Cell<[u32; 2]> = const { Cell::new([0, 0]) };
    static BUTTON_ICONS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn bump_probe(slot: usize) -> u32 {
    PROBE_GEN.with(|cell| {
        let mut gens = cell.get();
        gens[slot] = gens[slot].wrapping_add(1);
        cell.set(gens);
        gens[slot]
    })
}

fn reset_probe(slot: usize) {
    bump_probe(slot);
    let handles = handles();
    let button = if slot == 0 {
        handles.test1
    } else {
        handles.test2
    };
    set_text(button, "测速");
}

fn handles() -> Handles {
    HANDLES.with(|cell| cell.get().expect("控件尚未创建"))
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn set_text(hwnd: HWND, text: &str) {
    let buffer = wide(text);
    // 安全性：buffer 以 NUL 结尾且在调用期间有效。
    unsafe { SetWindowTextW(hwnd, buffer.as_ptr()) };
}

pub fn get_text(hwnd: HWND) -> String {
    // 安全性：先查询长度，再读取到足够大的缓冲区。
    unsafe {
        let length = GetWindowTextLengthW(hwnd);
        if length <= 0 {
            return String::new();
        }
        let mut buffer = vec![0_u16; length as usize + 1];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), length + 1);
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }
}

pub fn send(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // 安全性：仅向本进程创建的控件发送标准消息。
    unsafe { SendMessageW(hwnd, message, wparam, lparam) }
}

fn add_item(combo: HWND, text: &str) {
    let buffer = wide(text);
    send(combo, CB_ADDSTRING, 0, buffer.as_ptr() as LPARAM);
}

fn is_checked(hwnd: HWND) -> bool {
    send(hwnd, BM_GETCHECK, 0, 0) == 1
}

fn set_status(text: &str) {
    set_text(handles().status, text);
}

fn post_boxed<T>(hwnd: usize, message: u32, wparam: WPARAM, value: T) {
    let pointer = Box::into_raw(Box::new(value)) as LPARAM;
    // 安全性：窗口句柄来自主窗口；若投递失败则立即回收内存。
    if unsafe { PostMessageW(hwnd as HWND, message, wparam, pointer) } == 0 {
        // 安全性：pointer 刚由 Box::into_raw 生成且未被消费。
        drop(unsafe { Box::from_raw(pointer as *mut T) });
    }
}

fn take_boxed<T>(lparam: LPARAM) -> T {
    // 安全性：lparam 来自 post_boxed 中的 Box::into_raw，且每条消息只消费一次。
    *unsafe { Box::from_raw(lparam as *mut T) }
}

/// 创建一个标准子控件。
pub unsafe fn control(
    parent: HWND,
    class: PCWSTR,
    text: &str,
    style: u32,
    ex_style: u32,
    id: i32,
) -> HWND {
    let text = wide(text);
    // 安全性：参数均有效，控件由父窗口持有。
    unsafe {
        CreateWindowExW(
            ex_style,
            class,
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            parent,
            id as usize as _,
            GetModuleHandleW(null()),
            null(),
        )
    }
}

/// 创建按 DPI 缩放的标准界面字体（由调用方负责释放）。
pub unsafe fn create_ui_font(dpi: i32) -> usize {
    // 安全性：CreateFontW 参数合法，字体名称以 NUL 结尾。
    unsafe {
        CreateFontW(
            -(9 * dpi / 72),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Microsoft YaHei UI"),
        ) as usize
    }
}

/// 加载系统标准尺寸的应用图标（大图标用于任务栏，小图标用于标题栏）。
pub unsafe fn load_app_icon(small: bool) -> HICON {
    // 安全性：GetSystemMetrics 与 LoadImageW 使用共享资源句柄，无需手动释放。
    unsafe {
        let (mx, my) = if small {
            (SM_CXSMICON, SM_CYSMICON)
        } else {
            (SM_CXICON, SM_CYICON)
        };
        LoadImageW(
            GetModuleHandleW(null()),
            1 as PCWSTR,
            IMAGE_ICON,
            GetSystemMetrics(mx),
            GetSystemMetrics(my),
            LR_SHARED,
        ) as HICON
    }
}

pub fn run() {
    ENTRIES.with(|cell| *cell.borrow_mut() = store::load());
    // 安全性：标准 Win32 窗口创建与消息循环，所有指针在调用期间有效。
    unsafe {
        let init = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_LISTVIEW_CLASSES | ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&raw const init);

        let instance = GetModuleHandleW(null());
        let class_name = w!("DnsJumperWindow");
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

        let dpi = GetDpiForSystem();
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: CLIENT_W * dpi as i32 / 96,
            bottom: CLIENT_H * dpi as i32 / 96,
        };
        AdjustWindowRectExForDpi(&raw mut rect, style, 0, 0, dpi);

        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let x = work.left + (work.right - work.left - width) / 2;
        let y = work.top + (work.bottom - work.top - height) / 2;

        let hwnd = CreateWindowExW(
            0,
            class_name,
            w!("DNS Jumper"),
            style,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(settings::dialog_for(hwnd, &message), &raw const message) == 0 {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
    }
}

unsafe fn create_controls(hwnd: HWND) {
    const TAB: u32 = WS_TABSTOP;
    const COMBO: u32 = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | TAB;
    const PUSH: u32 = BS_PUSHBUTTON as u32 | TAB;
    const LEFT_PUSH: u32 = BS_PUSHBUTTON as u32 | BS_LEFT as u32 | TAB;
    const EDIT: u32 = ES_AUTOHSCROLL as u32 | TAB;

    // 安全性：以下均为标准系统控件创建。
    let handles = unsafe {
        Handles {
            label1: control(hwnd, w!("STATIC"), "选择网络适配器", 0, 0, 0),
            adapter: control(hwnd, w!("COMBOBOX"), "", COMBO, 0, ID_ADAPTER),
            refresh: control(hwnd, w!("BUTTON"), "", PUSH, 0, ID_REFRESH),
            network: control(hwnd, w!("BUTTON"), "", PUSH, 0, ID_NETWORK),
            label2: control(hwnd, w!("STATIC"), "选择一个 DNS 服务器", 0, 0, 0),
            dns: control(hwnd, w!("COMBOBOX"), "", COMBO, 0, ID_DNS),
            custom: control(
                hwnd,
                w!("BUTTON"),
                "自定义 DNS 服务器",
                BS_AUTOCHECKBOX as u32 | TAB,
                0,
                ID_CUSTOM,
            ),
            edit1: control(hwnd, w!("EDIT"), "", EDIT, WS_EX_CLIENTEDGE, ID_EDIT1),
            test1: control(hwnd, w!("BUTTON"), "测速", PUSH, 0, ID_TEST1),
            edit2: control(hwnd, w!("EDIT"), "", EDIT, WS_EX_CLIENTEDGE, ID_EDIT2),
            test2: control(hwnd, w!("BUTTON"), "测速", PUSH, 0, ID_TEST2),
            apply: control(
                hwnd,
                w!("BUTTON"),
                "应用 DNS",
                BS_DEFPUSHBUTTON as u32 | BS_LEFT as u32 | TAB,
                0,
                ID_APPLY,
            ),
            fastest: control(hwnd, w!("BUTTON"), "最快 DNS", LEFT_PUSH, 0, ID_FASTEST),
            clear: control(hwnd, w!("BUTTON"), "清除 DNS", LEFT_PUSH, 0, ID_CLEAR),
            settings: control(hwnd, w!("BUTTON"), "DNS 列表…", LEFT_PUSH, 0, ID_SETTINGS),
            status: control(hwnd, w!("STATIC"), "", 0x4000, 0, 0),
        }
    };
    HANDLES.with(|cell| cell.set(Some(handles)));

    // 安全性：为纯图标按钮绑定系统悬停提示。
    unsafe {
        attach_tooltips(
            hwnd,
            &[
                (handles.refresh, "刷新网络适配器"),
                (handles.network, "打开 Windows 网络连接"),
            ],
        );
    }

    add_item(handles.adapter, "- 所有网络适配器");
    send(handles.adapter, CB_SETCURSEL, 0, 0);
    fill_dns_combo(0);

    layout(hwnd);
    sync_edits();
    set_status("正在读取网络适配器…");
    spawn_refresh(hwnd as usize);
}

fn fill_dns_combo(selected: usize) {
    let combo = handles().dns;
    send(combo, CB_RESETCONTENT, 0, 0);
    ENTRIES.with(|cell| {
        for (index, entry) in cell.borrow().iter().enumerate() {
            add_item(combo, &format!("{}. {}", index + 1, entry.name));
        }
    });
    send(combo, CB_SETCURSEL, selected, 0);
    fit_combo_dropdown(combo);
}

/// 根据下拉项中最长文本动态调整展开宽度，避免长网卡名或 DNS 名被截断。
fn fit_combo_dropdown(combo: HWND) {
    let font = FONT.with(Cell::get);
    if font == 0 {
        return;
    }
    let count = send(combo, CB_GETCOUNT, 0, 0);
    if count <= 0 {
        return;
    }
    // 安全性：GetDC / SelectObject / GetTextExtentPoint32W / ReleaseDC 成对调用并恢复旧字体。
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(combo, &raw mut rect);
        let min_width = (rect.right - rect.left).max(0);
        let dpi = GetDpiForWindow(combo).max(96) as i32;

        let hdc = GetDC(combo);
        if hdc.is_null() {
            return;
        }
        let previous = SelectObject(hdc, font as _);
        let mut max_text = 0_i32;
        let mut buffer = Vec::new();
        for index in 0..count as usize {
            let length = send(combo, CB_GETLBTEXTLEN, index, 0);
            if length <= 0 {
                continue;
            }
            buffer.resize(length as usize + 1, 0_u16);
            let copied = send(combo, CB_GETLBTEXT, index, buffer.as_mut_ptr() as LPARAM);
            if copied > 0 {
                let mut size: SIZE = std::mem::zeroed();
                if GetTextExtentPoint32W(hdc, buffer.as_ptr(), copied as i32, &raw mut size) != 0 {
                    max_text = max_text.max(size.cx);
                }
            }
        }
        SelectObject(hdc, previous);
        ReleaseDC(combo, hdc);

        let padding = 16 * dpi / 96
            + if count > 10 {
                GetSystemMetrics(SM_CXVSCROLL)
            } else {
                0
            };
        let desired = (max_text + padding).max(min_width).min(480 * dpi / 96);
        send(combo, CB_SETDROPPEDWIDTH, desired as WPARAM, 0);
    }
}

/// 为纯图标按钮注册原生系统悬停提示。
unsafe fn attach_tooltips(parent: HWND, items: &[(HWND, &str)]) {
    // 安全性：创建由 parent 持有的 Tooltip 控件并依次注册各子按钮句柄。
    unsafe {
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            parent,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if tip.is_null() {
            return;
        }
        send(tip, TTM_SETMAXTIPWIDTH, 0, 260);
        for &(target, text) in items {
            let mut buffer = wide(text);
            let info = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: parent,
                uId: target as usize,
                lpszText: buffer.as_mut_ptr(),
                ..Default::default()
            };
            send(tip, TTM_ADDTOOLW, 0, &raw const info as LPARAM);
        }
    }
}

/// 按当前 DPI 选择原尺寸多分辨率 Lucide 图标，通过原生 ImageList 挂到按钮上。
unsafe fn apply_button_icons(handles: Handles, dpi: i32) {
    let icon_px = match dpi {
        ..=108 => 16,
        109..=132 => 20,
        133..=168 => 24,
        _ => 32,
    };
    let s = |value: i32| value * dpi / 96;
    let specs = [
        (handles.apply, ICON_APPLY, false),
        (handles.fastest, ICON_FASTEST, false),
        (handles.clear, ICON_CLEAR, false),
        (handles.settings, ICON_LIST, false),
        (handles.refresh, ICON_REFRESH, true),
        (handles.network, ICON_NETWORK, true),
    ];

    // 安全性：先为每个按钮绑定新 ImageList，再销毁旧列表与临时 HICON，避免悬空引用。
    unsafe {
        let instance = GetModuleHandleW(null());
        let mut next_lists = Vec::with_capacity(specs.len());
        for (button, resource_id, centered) in specs {
            let hicon = LoadImageW(
                instance,
                resource_id as usize as PCWSTR,
                IMAGE_ICON,
                icon_px,
                icon_px,
                LR_DEFAULTCOLOR,
            ) as HICON;
            if hicon.is_null() {
                continue;
            }
            let himl = ImageList_Create(icon_px, icon_px, ILC_COLOR32 | ILC_MASK, 1, 0);
            if himl != 0 {
                ImageList_ReplaceIcon(himl, -1, hicon);
                let config = BUTTON_IMAGELIST {
                    himl,
                    margin: if centered {
                        RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        }
                    } else {
                        RECT {
                            left: s(8),
                            top: 0,
                            right: s(5),
                            bottom: 0,
                        }
                    },
                    uAlign: if centered {
                        BUTTON_IMAGELIST_ALIGN_CENTER
                    } else {
                        BUTTON_IMAGELIST_ALIGN_LEFT
                    },
                };
                send(button, BCM_SETIMAGELIST, 0, &raw const config as LPARAM);
                next_lists.push(himl as usize);
            }
            DestroyIcon(hicon);
        }

        let previous =
            BUTTON_ICONS.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), next_lists));
        for himl in previous {
            if himl != 0 {
                ImageList_Destroy(himl as _);
            }
        }
    }
}

fn layout(hwnd: HWND) {
    let handles = handles();
    // 安全性：仅操作本进程窗口与 GDI 对象。
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let s = |value: i32| value * dpi / 96;
        let place = |control: HWND, x: i32, y: i32, width: i32, height: i32| {
            MoveWindow(control, s(x), s(y), s(width), s(height), 1);
        };

        place(handles.label1, 122, 8, 288, 16);
        place(handles.adapter, 122, 24, 228, 200);

        place(handles.label2, 122, 54, 288, 16);
        place(handles.dns, 122, 70, 288, 240);
        place(handles.custom, 122, 98, 288, 18);
        place(handles.edit1, 122, 118, 98, 24);
        place(handles.test1, 222, 118, 42, 24);
        place(handles.edit2, 268, 118, 98, 24);
        place(handles.test2, 368, 118, 42, 24);
        place(handles.apply, 10, 58, 102, 24);
        place(handles.fastest, 10, 85, 102, 24);
        place(handles.clear, 10, 112, 102, 24);
        place(handles.settings, 10, 139, 102, 24);
        place(handles.status, 122, 148, 288, 16);

        let font = create_ui_font(dpi);
        let old = FONT.with(|cell| cell.replace(font));
        for control in [
            handles.label1,
            handles.adapter,
            handles.refresh,
            handles.network,
            handles.label2,
            handles.dns,
            handles.custom,
            handles.edit1,
            handles.edit2,
            handles.test1,
            handles.test2,
            handles.apply,
            handles.fastest,
            handles.clear,
            handles.settings,
            handles.status,
        ] {
            SendMessageW(control, WM_SETFONT, font as WPARAM, 1);
        }
        if old != 0 {
            DeleteObject(old as _);
        }

        // 按钮高度与下拉框实际高度保持一致，并与其顶边对齐。
        let mut combo_rect: RECT = std::mem::zeroed();
        GetWindowRect(handles.adapter, &raw mut combo_rect);
        let combo_height = combo_rect.bottom - combo_rect.top;
        MoveWindow(handles.refresh, s(354), s(24), s(26), combo_height, 1);
        MoveWindow(handles.network, s(384), s(24), s(26), combo_height, 1);
        apply_button_icons(handles, dpi);
        fit_combo_dropdown(handles.adapter);
        fit_combo_dropdown(handles.dns);

        let icon = ICON.with(|cell| cell.replace(0));
        if icon != 0 {
            DestroyIcon(icon as _);
        }
        let size = s(48);
        let instance = GetModuleHandleW(null());
        let icon = LoadImageW(
            instance,
            1 as PCWSTR,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        ICON.with(|cell| cell.set(icon as usize));
        InvalidateRect(hwnd, null(), 1);
    }
}

fn selected_entry() -> Option<Entry> {
    let index = send(handles().dns, CB_GETCURSEL, 0, 0);
    if index < 0 {
        return None;
    }
    ENTRIES.with(|cell| cell.borrow().get(index as usize).cloned())
}

fn sync_edits() {
    let handles = handles();
    let custom = is_checked(handles.custom);
    // 安全性：仅启用或禁用本进程控件。
    unsafe {
        EnableWindow(handles.edit1, i32::from(custom));
        EnableWindow(handles.edit2, i32::from(custom));
    }
    if !custom {
        let entry = selected_entry();
        set_text(
            handles.edit1,
            entry.as_ref().map_or("", |e| e.dns1.as_str()),
        );
        set_text(
            handles.edit2,
            entry.as_ref().map_or("", |e| e.dns2.as_str()),
        );
    }
    reset_probe(0);
    reset_probe(1);
}

fn selected_adapters() -> Vec<Adapter> {
    let index = send(handles().adapter, CB_GETCURSEL, 0, 0);
    ADAPTERS.with(|cell| {
        let adapters = cell.borrow();
        if index <= 0 {
            adapters.clone()
        } else {
            adapters
                .get(index as usize - 1)
                .cloned()
                .into_iter()
                .collect()
        }
    })
}

/// 使用小栈空间派生轻量后台线程，避免默认 2 MB 线程栈开销。
fn spawn_worker(task: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(task);
}

fn spawn_refresh(hwnd: usize) {
    if REFRESHING.with(|cell| cell.replace(true)) {
        return;
    }
    spawn_worker(move || post_boxed(hwnd, WM_ADAPTERS, 0, platform::list_adapters()));
}

fn current_servers() -> Result<Vec<IpAddr>, String> {
    let handles = handles();
    dns::parse_servers(&get_text(handles.edit1), &get_text(handles.edit2))
}

fn set_busy(busy: bool) {
    BUSY.with(|cell| cell.set(busy));
    let handles = handles();
    let enabled = i32::from(!busy);
    // 安全性：仅切换本进程操作按钮的可用状态。
    unsafe {
        EnableWindow(handles.apply, enabled);
        EnableWindow(handles.fastest, enabled);
        EnableWindow(handles.clear, enabled);
    }
}

fn start_job(
    hwnd: HWND,
    message: &str,
    job: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    if BUSY.with(Cell::get) {
        return;
    }
    set_busy(true);
    set_status(message);
    let hwnd = hwnd as usize;
    spawn_worker(move || post_boxed(hwnd, WM_DONE, 0, job()));
}

fn show_adapter_dns() {
    let index = send(handles().adapter, CB_GETCURSEL, 0, 0);
    if index <= 0 {
        set_status("");
        return;
    }
    let summary = ADAPTERS.with(|cell| {
        let adapters = cell.borrow();
        let adapter = adapters.get(index as usize - 1)?;
        if adapter.ipv4_dns.is_empty() && adapter.ipv6_dns.is_empty() {
            return Some("当前 DNS：自动获取".to_owned());
        }
        let mut text = String::from("当前 DNS：");
        for (idx, addr) in adapter
            .ipv4_dns
            .iter()
            .chain(adapter.ipv6_dns.iter())
            .enumerate()
        {
            if idx > 0 {
                text.push_str(" · ");
            }
            text.push_str(addr);
        }
        Some(text)
    });
    set_status(summary.as_deref().unwrap_or(""));
}

fn on_command(hwnd: HWND, id: i32, notify: u32) {
    let handles = handles();
    match id {
        ID_ADAPTER if notify == CBN_SELCHANGE => show_adapter_dns(),
        ID_DNS if notify == CBN_SELCHANGE => sync_edits(),
        ID_CUSTOM => sync_edits(),
        ID_EDIT1 if notify == EN_CHANGE && is_checked(handles.custom) => reset_probe(0),
        ID_EDIT2 if notify == EN_CHANGE && is_checked(handles.custom) => reset_probe(1),
        ID_REFRESH => {
            set_status("正在刷新网络适配器…");
            spawn_refresh(hwnd as usize);
        }
        ID_NETWORK => {
            if let Err(error) = platform::open_network_connections() {
                set_status(&error);
            }
        }
        ID_SETTINGS => settings::open(hwnd),
        ID_APPLY => {
            let servers = match current_servers() {
                Ok(servers) => servers,
                Err(error) => return set_status(&error),
            };
            let adapters = selected_adapters();
            if adapters.is_empty() {
                return set_status("没有可用的网络适配器。");
            }
            start_job(hwnd, "正在应用 DNS…", move || {
                let count = platform::set_dns(&adapters, &servers)?;
                let _ = platform::flush_dns_cache();
                Ok(format!("DNS 已应用到 {count} 个网络适配器。"))
            });
        }
        ID_CLEAR => {
            let adapters = selected_adapters();
            if adapters.is_empty() {
                return set_status("没有可用的网络适配器。");
            }
            start_job(hwnd, "正在清除 DNS…", move || {
                let count = platform::use_dhcp(&adapters)?;
                let _ = platform::flush_dns_cache();
                Ok(format!("已将 {count} 个网络适配器恢复为自动获取。"))
            });
        }
        ID_FASTEST => {
            if BUSY.with(Cell::get) {
                return;
            }
            set_busy(true);
            set_status("正在测试 DNS 列表，请稍候…");
            let entries = ENTRIES.with(|cell| cell.borrow().clone());
            let hwnd = hwnd as usize;
            spawn_worker(move || {
                post_boxed(hwnd, WM_FASTEST, 0, dns::probe_fastest(&entries));
            });
        }
        ID_TEST1 | ID_TEST2 => {
            let (edit, button, slot) = if id == ID_TEST1 {
                (handles.edit1, handles.test1, 0)
            } else {
                (handles.edit2, handles.test2, 1)
            };
            let Ok(address) = get_text(edit).trim().parse::<IpAddr>() else {
                return set_status("请先填写有效的 DNS 地址。");
            };
            let generation = bump_probe(slot);
            set_text(button, "…");
            let hwnd = hwnd as usize;
            spawn_worker(move || {
                post_boxed(hwnd, WM_PROBE, slot, (generation, dns::probe_one(address)));
            });
        }
        _ => {}
    }
}

/// 弹出结果提示框（成功 / 失败）。
fn notify(hwnd: HWND, text: &str, error: bool) {
    let text = wide(text);
    let icon = if error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    // 安全性：以 NUL 结尾的宽字符串，在调用期间有效。
    unsafe {
        MessageBoxW(hwnd, text.as_ptr(), w!("DNS Jumper"), MB_OK | icon);
    }
}

fn on_adapters(result: Result<Vec<Adapter>, String>) {
    REFRESHING.with(|cell| cell.set(false));
    let handles = handles();
    match result {
        Ok(adapters) => {
            let list_changed = ADAPTERS.with(|cell| {
                let current = cell.borrow();
                current.len() != adapters.len()
                    || current
                        .iter()
                        .zip(adapters.iter())
                        .any(|(a, b)| a.id != b.id || a.name != b.name)
            });
            if list_changed {
                let previous = {
                    let index = send(handles.adapter, CB_GETCURSEL, 0, 0);
                    ADAPTERS.with(|cell| {
                        (index > 0)
                            .then(|| cell.borrow().get(index as usize - 1).map(|a| a.id.clone()))
                            .flatten()
                    })
                };
                send(handles.adapter, CB_RESETCONTENT, 0, 0);
                add_item(handles.adapter, "- 所有网络适配器");
                let mut selected = 0;
                for (index, adapter) in adapters.iter().enumerate() {
                    add_item(handles.adapter, &adapter.name);
                    if previous.as_deref() == Some(adapter.id.as_str()) {
                        selected = index + 1;
                    }
                }
                send(handles.adapter, CB_SETCURSEL, selected, 0);
                fit_combo_dropdown(handles.adapter);
            }
            let empty = adapters.is_empty();
            ADAPTERS.with(|cell| *cell.borrow_mut() = adapters);
            if empty {
                set_status("未发现已连接的网络适配器。");
            } else if !BUSY.with(Cell::get) && !KEEP_STATUS.with(|cell| cell.replace(false)) {
                show_adapter_dns();
            }
        }
        Err(error) => set_status(&error),
    }
}

fn on_fastest(result: Option<(usize, u128)>) {
    set_busy(false);
    let handles = handles();
    let Some((index, latency)) = result else {
        return set_status("没有 DNS 服务器响应，请检查网络连接。");
    };
    send(handles.dns, CB_SETCURSEL, index, 0);
    send(handles.custom, BM_SETCHECK, 0, 0);
    sync_edits();
    set_text(handles.test1, &format!("{latency}ms"));
    let name = ENTRIES.with(|cell| {
        cell.borrow()
            .get(index)
            .map(|entry| entry.name.clone())
            .unwrap_or_default()
    });
    set_status(&format!(
        "最快：{name}（{latency} 毫秒），点击“应用 DNS”生效。"
    ));
}

fn on_entries_changed() {
    let handles = handles();
    let count = ENTRIES.with(|cell| cell.borrow().len());
    let current = send(handles.dns, CB_GETCURSEL, 0, 0).max(0) as usize;
    fill_dns_combo(current.min(count.saturating_sub(1)));
    sync_edits();
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // 安全性：窗口过程由系统在 UI 线程调用，指针参数遵循对应消息约定。
    unsafe {
        match message {
            WM_CREATE => {
                create_controls(hwnd);
                0
            }
            WM_COMMAND => {
                on_command(
                    hwnd,
                    (wparam & 0xffff) as i32,
                    ((wparam >> 16) & 0xffff) as u32,
                );
                0
            }
            WM_ADAPTERS => {
                on_adapters(take_boxed(lparam));
                0
            }
            WM_DONE => {
                set_busy(false);
                let result: Result<String, String> = take_boxed(lparam);
                match result {
                    Ok(text) => {
                        set_status(&text);
                        KEEP_STATUS.with(|cell| cell.set(true));
                        spawn_refresh(hwnd as usize);
                        notify(hwnd, &text, false);
                    }
                    Err(error) => {
                        set_status(&error);
                        notify(hwnd, &error, true);
                    }
                }
                0
            }
            WM_FASTEST => {
                on_fastest(take_boxed(lparam));
                0
            }
            WM_PROBE => {
                let (generation, result): (u32, Option<u128>) = take_boxed(lparam);
                let slot = wparam;
                if slot < 2 && PROBE_GEN.with(|cell| cell.get()[slot]) == generation {
                    let handles = handles();
                    let button = if slot == 0 {
                        handles.test1
                    } else {
                        handles.test2
                    };
                    set_text(
                        button,
                        &result.map_or_else(|| "无响应".to_owned(), |ms| format!("{ms}ms")),
                    );
                }
                0
            }
            WM_ENTRIES_CHANGED => {
                on_entries_changed();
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
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &raw mut paint);
                let icon = ICON.with(Cell::get);
                if icon != 0 {
                    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                    let size = 48 * dpi / 96;
                    DrawIconEx(
                        hdc,
                        37 * dpi / 96,
                        6 * dpi / 96,
                        icon as _,
                        size,
                        size,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                }
                EndPaint(hwnd, &raw const paint);
                0
            }
            WM_DESTROY => {
                for himl in BUTTON_ICONS.with(|cell| std::mem::take(&mut *cell.borrow_mut())) {
                    if himl != 0 {
                        ImageList_Destroy(himl as _);
                    }
                }
                let font = FONT.with(|cell| cell.replace(0));
                if font != 0 {
                    DeleteObject(font as _);
                }
                let icon = ICON.with(|cell| cell.replace(0));
                if icon != 0 {
                    DestroyIcon(icon as _);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}
