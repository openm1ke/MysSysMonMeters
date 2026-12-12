#![windows_subsystem = "windows"]
mod options;
mod render;
mod stats;
use stats::Stats;
use std::{
    cell::RefCell,
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::null_mut,
    sync::mpsc::{self, Receiver},
    time::SystemTime,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const TRAY: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
fn icon() -> HICON {
    unsafe { LoadIconW(GetModuleHandleW(null_mut()), 101usize as _) }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn path(var: &str, file: &str) -> PathBuf {
    static PORTABLE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let dir = PORTABLE
        .get_or_init(|| {
            let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
            folder
                .join("portable.flag")
                .is_file()
                .then(|| folder.join("data"))
        })
        .clone()
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os(var).unwrap_or_default()).join("RustTaskbarMonitor")
        });
    let _ = fs::create_dir_all(&dir);
    dir.join(file)
}
fn log(msg: impl std::fmt::Display) {
    if let Ok(mut f) = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path("LOCALAPPDATA", "app.log"))
    {
        let _ = writeln!(f, "{:?} {msg}", SystemTime::now());
    }
}
fn error(api: &str) {
    log(format!("{api}: {}", std::io::Error::last_os_error()))
}
fn config() -> PathBuf {
    path("APPDATA", "settings.json")
}
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Clone)]
#[serde(default)]
struct Settings {
    cpu: bool,
    ram: bool,
    network: bool,
    pass: bool,
    tray: bool,
    secondary: bool,
    light: Option<bool>,
    mode: usize,
    ram_mode: Option<usize>,
    charts: [bool; 2],
    english: bool,
    size: i32,
    interval: u64,
    colors: [Option<u32>; 4],
    labels: [String; 2],
    order: usize,
    gaps: [i32; 2],
    third_gap: i32,
    adapter: String,
    vram: bool,
    gpu_mode: usize,
    gpu_color: Option<u32>,
    gpu_label: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            cpu: true,
            ram: true,
            network: true,
            pass: false,
            tray: false,
            secondary: false,
            light: None,
            mode: 0,
            ram_mode: None,
            charts: [false; 2],
            english: false,
            size: 100,
            interval: 750,
            colors: [None; 4],
            labels: ["CPU".into(), "RAM".into()],
            order: 0,
            gaps: [4, 4],
            third_gap: 4,
            adapter: String::new(),
            vram: false,
            gpu_mode: 0,
            gpu_color: None,
            gpu_label: "VRAM".into(),
        }
    }
}
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
impl Settings {
    fn order(&self) -> [usize; 4] {
        let [a, b, c] = ORDERS[self.order % 6];
        match self.order / 6 {
            1 => [4, a, b, c],
            2 => [a, 4, b, c],
            3 => [a, b, 4, c],
            _ => [a, b, c, 4],
        }
    }
    fn gap(&self, pos: usize) -> i32 {
        self.gaps
            .get(pos)
            .copied()
            .unwrap_or(self.third_gap)
            .clamp(0, 20)
    }
    fn label(&self, i: usize) -> &str {
        if i == 4 {
            &self.gpu_label
        } else {
            &self.labels[i]
        }
        .trim()
    }
    fn tr<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.english { en } else { ru }
    }
    fn style(&self, i: usize) -> usize {
        if i == 4 {
            self.gpu_mode
        } else if i == 0 {
            self.mode
        } else {
            self.ram_mode.unwrap_or(self.mode)
        }
        .min(4)
    }
    fn scaled(&self, dpi: i32) -> i32 {
        dpi * self.size.clamp(80, 125) / 100
    }

    fn save(&self) {
        if let Err(e) = fs::write(config(), serde_json::to_vec_pretty(self).unwrap()) {
            log(e)
        }
    }
    fn load() -> Self {
        fs::read(config())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).map_err(log).ok())
            .unwrap_or_default()
    }
    fn enabled(&self) -> [bool; 5] {
        [self.cpu, self.ram, self.network, self.network, self.vram]
    }
}
fn system_light() -> bool {
    unsafe {
        let mut v = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut v).cast(),
            &mut 4,
        ) == 0
            && v != 0
    }
}
#[derive(Debug, PartialEq, Clone, Copy)]
struct Place {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: i32,
    bar: usize,
    tray: usize,
    monitor: usize,
    bounds: [i32; 4],
    vertical: bool,
}
fn rect(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    (!hwnd.is_null() && unsafe { GetWindowRect(hwnd, &mut r) } != 0).then_some(r)
}
fn fullscreen(m: RECT, bar: HWND) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h == bar || h == GetShellWindow() || IsIconic(h) != 0 {
            return false;
        }
        let mut class = [0; 64];
        let n = GetClassNameW(h, class.as_mut_ptr(), 64);
        if matches!(
            String::from_utf16_lossy(&class[..n as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        rect(h).is_some_and(|r| {
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        })
    }
}
fn locate(s: &Settings) -> Result<Place, &'static str> {
    unsafe {
        let bar = FindWindowW(
            if s.secondary {
                w!("Shell_SecondaryTrayWnd")
            } else {
                w!("Shell_TrayWnd")
            },
            null_mut(),
        );
        locate_bar(s, bar, fullscreen)
    }
}
fn locate_bar(
    s: &Settings,
    bar: HWND,
    is_fullscreen: impl FnOnce(RECT, HWND) -> bool,
) -> Result<Place, &'static str> {
    unsafe {
        let r = rect(bar).ok_or("taskbar unavailable")?;
        let tray = FindWindowExW(bar, null_mut(), w!("TrayNotifyWnd"), null_mut());
        let anchor = if s.secondary && tray.is_null() {
            FindWindowExW(bar, null_mut(), w!("ClockButton"), null_mut())
        } else {
            tray
        };
        let t = rect(anchor);
        if !s.secondary && t.is_none() {
            return Err("TrayNotifyWnd unavailable");
        }
        let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info) == 0 {
            return Err("GetMonitorInfoW failed");
        }
        let m = info.rcMonitor;
        if IsWindowVisible(bar) == 0
            || r.top < m.top - 1
            || r.bottom > m.bottom + 1
            || r.left < m.left - 1
            || r.right > m.right + 1
        {
            return Err("auto-hidden");
        }
        if is_fullscreen(m, bar) {
            return Err("fullscreen");
        }
        let mut dx = 0;
        let mut dy = 0;
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 {
            dx
        } else {
            GetDpiForWindow(bar)
        } as i32;
        if dpi == 0 {
            return Err("DPI unavailable");
        }
        let scale = |v: i32| v * dpi / 96;
        let vertical = r.bottom - r.top > r.right - r.left;
        // Multi-row Windows 10 taskbars can put running apps on the bottom row.
        let upper_row = !vertical && r.bottom - r.top >= scale(58);
        let available = if upper_row {
            (r.bottom - r.top) / 2
        } else {
            r.bottom - r.top
        };
        let dpi = if vertical {
            s.scaled(dpi)
        } else {
            s.scaled(dpi).min(available * 96 / 27).max(1)
        };
        let scale = |v: i32| v * dpi / 96;
        let width = if vertical {
            r.right - r.left
        } else {
            render::width(s, dpi)
        };
        let height = if upper_row {
            (r.bottom - r.top) / 2
        } else if vertical {
            render::vertical_height(s, dpi)
        } else {
            r.bottom - r.top
        };
        let x = if vertical {
            r.left
        } else {
            t.map_or(r.right - scale(100), |v| v.left) - width - scale(5)
        };
        let y = if vertical {
            t.map_or(r.bottom - scale(100), |v| v.top) - height - scale(4)
        } else {
            r.top
        };
        if x < r.left || y < r.top || x + width > r.right || y + height > r.bottom {
            return Err("no space");
        }
        Ok(Place {
            x,
            y,
            width,
            height,
            dpi,
            bar: bar as _,
            tray: tray as _,
            monitor: mon as _,
            bounds: [r.left, r.top, r.right, r.bottom],
            vertical,
        })
    }
}
struct App {
    settings: Settings,
    rx: Receiver<Stats>,
    stats: Stats,
    place: Option<Place>,
    reason: &'static str,
    created: u32,
    icon: bool,
    light: bool,
    ticks: u32,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
impl App {
    fn notify(&mut self, h: HWND, op: u32) {
        unsafe {
            let mut n = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as _,
                hWnd: h,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: icon(),
                ..Default::default()
            };
            let mut tip = self.stats.0[..4].join("\n");
            if self.settings.vram {
                tip.push_str(&format!("\n{}", self.stats.0[4]));
            }
            tip.push_str(&format!(
                "\n{}",
                self.stats
                    .interface(&self.settings.adapter, self.settings.english)
            ));
            // NOTIFYICONDATAW is packed on x86.
            let mut tooltip = [0u16; 128];
            for (dest, ch) in tooltip.iter_mut().take(127).zip(tip.encode_utf16()) {
                *dest = ch
            }
            n.szTip = tooltip;
            self.icon = Shell_NotifyIconW(op, &n) != 0
                || (op == NIM_ADD && Shell_NotifyIconW(NIM_MODIFY, &n) != 0);
            if !self.icon && op != NIM_DELETE {
                error("Shell_NotifyIconW")
            }
        }
    }
    fn update(&mut self, h: HWND, force: bool) {
        unsafe {
            self.ticks = self.ticks.wrapping_add(1);
            let retry = self.ticks.is_multiple_of(20);
            let mut dirty = force;
            let mut devices_changed = false;
            while let Ok(mut data) = self.rx.try_recv() {
                data.select(&self.settings.adapter);
                devices_changed |= data.3.gpu != self.stats.3.gpu
                    || data
                        .3
                        .adapters
                        .iter()
                        .map(|a| (&a.key, &a.name, a.auto, a.up))
                        .ne(self
                            .stats
                            .3
                            .adapters
                            .iter()
                            .map(|a| (&a.key, &a.name, a.auto, a.up)));
                dirty |= data != self.stats;
                self.stats = data
            }
            if dirty {
                let dialog = GetLastActivePopup(h);
                if dialog != h && !dialog.is_null() {
                    PostMessageW(dialog, WM_APP, devices_changed as usize, 0);
                }
            }
            if !self.icon && (force || retry) {
                self.notify(h, NIM_ADD)
            } else if self.icon && dirty {
                self.notify(h, NIM_MODIFY)
            }
            if force {
                stats::set_interval(self.settings.interval);
                self.light = self.settings.light.unwrap_or_else(system_light);
                let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                SetWindowLongW(
                    h,
                    GWL_EXSTYLE,
                    if self.settings.pass {
                        style | WS_EX_TRANSPARENT
                    } else {
                        style & !WS_EX_TRANSPARENT
                    } as i32,
                );
            }
            let target = if self.settings.tray || !self.settings.enabled().contains(&true) {
                Err("tray only")
            } else {
                locate(&self.settings)
            };
            let target = target.and_then(|p| {
                if force || self.place != Some(p) || retry {
                    if self.place != Some(p) {
                        log(format!("position {p:?}"))
                    }
                    if SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        p.x,
                        p.y,
                        p.width,
                        p.height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    ) == 0
                    {
                        error("SetWindowPos");
                        return Err("placement failed");
                    }
                    dirty |= self.place != Some(p);
                }
                Ok(p)
            });
            match target {
                Ok(p) => {
                    if !self.reason.is_empty() {
                        log("taskbar attached")
                    }
                    self.reason = "";
                    self.place = Some(p);
                    if dirty {
                        render::show(h, p, &self.settings, &self.stats, self.light);
                    }
                }
                Err(reason) => {
                    if self.place.take().is_some() {
                        ShowWindow(h, SW_HIDE);
                    }
                    if self.reason != reason
                        || (retry && !matches!(reason, "tray only" | "fullscreen" | "auto-hidden"))
                    {
                        log(format!("tray fallback: {reason}, retry={retry}"))
                    }
                    self.reason = reason;
                }
            }
        }
    }
}
fn startup() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("RustTaskbarMonitor"),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut 0,
        ) == 0
    }
}
fn toggle_startup() {
    let mut cmd = Command::new("reg.exe");
    let on = startup();
    cmd.args([
        if on { "delete" } else { "add" },
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v",
        "RustTaskbarMonitor",
        "/f",
    ]);
    if !on && let Ok(exe) = std::env::current_exe() {
        cmd.args(["/d", &format!("\"{}\"", exe.display())]);
    }
    if !cmd
        .creation_flags(0x08000000)
        .status()
        .is_ok_and(|s| s.success())
    {
        log("startup failed")
    }
}
fn task() {
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("taskmgr.exe"),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        log(format!("Task Manager: ShellExecuteW {result}"))
    }
}
fn menu(h: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        APP.with_borrow(|a| {
            let Some(app) = a else { return };
            let s = &app.settings;
            for (i, (title, on)) in [
                ("CPU", s.cpu),
                ("RAM", s.ram),
                (s.tr("Сеть", "Network"), s.network),
                (s.tr("Диспетчер задач", "Task Manager"), false),
                (s.tr("Пропускать клики", "Click through"), s.pass),
                (s.tr("Запускать с Windows", "Start with Windows"), startup()),
                (s.tr("Только в трее", "Tray only"), s.tray),
                (s.tr("Второй монитор", "Second monitor"), s.secondary),
                (s.tr("Настройки…", "Settings…"), false),
                (s.tr("Перечитать JSON", "Reload JSON"), false),
                (s.tr("Выход", "Exit"), false),
                ("VRAM", s.vram),
            ]
            .iter()
            .enumerate()
            {
                AppendMenuW(
                    menu,
                    if *on { MF_CHECKED } else { 0 },
                    i + 1,
                    wide(title).as_ptr(),
                );
            }
        });
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            h,
            null_mut(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        match id {
            0 => (),
            4 => task(),
            6 => toggle_startup(),
            9 => {
                options::open(h);
            }
            11 => {
                DestroyWindow(h);
            }
            _ => APP.with_borrow_mut(|a| {
                if let Some(app) = a {
                    let s = &mut app.settings;
                    match id {
                        1 => s.cpu ^= true,
                        2 => s.ram ^= true,
                        3 => s.network ^= true,
                        12 => s.vram ^= true,
                        5 => s.pass ^= true,
                        7 => s.tray ^= true,
                        8 => s.secondary ^= true,
                        10 => *s = Settings::load(),
                        _ => return,
                    }
                    if id != 10 {
                        s.save()
                    }
                    app.update(h, true)
                }
            }),
        }
    }
}
extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_DESTROY => {
                APP.with_borrow_mut(|a| {
                    if let Some(mut app) = a.take() {
                        app.notify(h, NIM_DELETE)
                    }
                });
                PostQuitMessage(0);
            }
            WM_PAINT => {
                ValidateRect(h, null_mut());
            }
            WM_ERASEBKGND => return 1,
            WM_LBUTTONUP => task(),
            WM_RBUTTONUP => menu(h),
            WM_APP => options::open(h),
            TRAY => match lp as u32 {
                WM_RBUTTONUP => menu(h),
                WM_LBUTTONDBLCLK => options::open(h),
                _ => (),
            },
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
                PostMessageW(h, REFRESH, 0, 0);
            }
            WM_SIZE | WM_WINDOWPOSCHANGED => {
                return DefWindowProcW(h, msg, wp, lp);
            }
            _ => {
                let handled = APP.with(|cell| {
                    let Ok(mut a) = cell.try_borrow_mut() else {
                        return false;
                    };
                    let Some(app) = a.as_mut() else { return false };
                    if msg == app.created && msg != 0 {
                        log("TaskbarCreated: reconnect");
                        app.icon = false;
                        app.place = None;
                        ShowWindow(h, SW_HIDE);
                    } else if msg != WM_TIMER && msg != REFRESH {
                        return false;
                    }
                    app.update(h, msg != WM_TIMER);
                    true
                });
                if !handled {
                    return DefWindowProcW(h, msg, wp, lp);
                }
            }
        }
        0
    }
}
fn main() {
    unsafe {
        let mutex = CreateMutexW(null_mut(), 0, w!("Local\\RustTaskbarMonitor"));
        if mutex.is_null() {
            error("CreateMutex");
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null_mut());
        let name = w!("RustTaskbarMonitor");
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: name,
            hIcon: icon(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            error("RegisterClass");
            return;
        }
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            name,
            name,
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if h.is_null() {
            error("CreateWindow");
            return;
        }
        let settings = Settings::load();
        if !config().exists() {
            settings.save()
        }
        stats::set_interval(settings.interval);
        let (tx, rx) = mpsc::sync_channel(2);
        std::thread::spawn(move || stats::collect(tx));
        APP.set(Some(App {
            settings,
            rx,
            stats: Stats::default(),
            place: None,
            reason: "",
            created: RegisterWindowMessageW(w!("TaskbarCreated")),
            icon: false,
            light: false,
            ticks: 0,
        }));
        SetTimer(h, 1, 250, None);
        PostMessageW(h, REFRESH, 0, 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_taskbar() {
        assert_eq!(
            locate_bar(&Settings::default(), null_mut(), fullscreen),
            Err("taskbar unavailable")
        );
    }
    #[test]
    fn explorer_reconnect() {
        unsafe {
            // Exercise discovery against disposable windows on the real desktop.
            let s = Settings::default();
            let make = || {
                let bar = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    null_mut(),
                    WS_POPUP | WS_VISIBLE,
                    0,
                    100,
                    1000,
                    60,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                assert!(!bar.is_null());
                bar
            };
            let class = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: GetModuleHandleW(null_mut()),
                lpszClassName: w!("TrayNotifyWnd"),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let mut previous = 0;
            for offset in [900, 800] {
                let bar = make();
                assert!(locate_bar(&s, bar, |_, _| false).is_err());
                let tray = CreateWindowExW(
                    0,
                    class.lpszClassName,
                    null_mut(),
                    WS_CHILD,
                    offset,
                    0,
                    100,
                    60,
                    bar,
                    null_mut(),
                    class.hInstance,
                    null_mut(),
                );
                assert!(!tray.is_null());
                assert_eq!(locate_bar(&s, bar, |_, _| true), Err("fullscreen"));
                let p = locate_bar(&s, bar, |_, _| false).unwrap();
                assert_ne!(previous, p.bar);
                previous = p.bar;
                assert!(p.x + p.width <= offset);
                DestroyWindow(bar);
                assert!(locate_bar(&s, bar, |_, _| false).is_err());
            }
            UnregisterClassW(class.lpszClassName, class.hInstance);
        }
    }
}
