use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, Dialogs::*};
const TIMES: [u64; 6] = [250, 500, 750, 1000, 2000, 5000];
thread_local! {static DRAFT:RefCell<Settings>=RefCell::new(Settings::default());}
pub fn open(h: HWND) {
    let s = APP.with_borrow(|a| a.as_ref().unwrap().settings.clone());
    DRAFT.set(s);
    unsafe {
        match DialogBoxParamW(
            GetModuleHandleW(null_mut()),
            201usize as _,
            h,
            Some(dialog),
            0,
        ) {
            1 => APP.with_borrow_mut(|a| {
                if let Some(app) = a {
                    let draft = DRAFT.with_borrow(Clone::clone);
                    if app.settings.adapter != draft.adapter {
                        app.stats.select(&draft.adapter);
                    }
                    app.settings = draft;
                    app.settings.save();
                    app.update(h, true)
                }
            }),
            -1 => error("DialogBoxParamW"),
            _ => (),
        }
    }
}
fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        let brush = CreateSolidBrush(c);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}
fn preview(item: &DRAWITEMSTRUCT, s: &Settings, light: bool) {
    let dc = item.hDC;
    let r = item.rcItem;
    let v = APP.with_borrow(|a| {
        let a = a.as_ref().unwrap();
        let mut v = a.stats.clone();
        if a.settings.adapter != s.adapter {
            v.select(&s.adapter);
        }
        v
    });
    unsafe {
        let w = r.right;
        let h = r.bottom;
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp);
        fill(mem, r, if light { 0xEDEDED } else { 0x241F1D });
        if s.enabled().contains(&true) {
            let placement = locate(s).ok().filter(|p| !p.vertical);
            let mut dpi = placement.map_or_else(
                || s.scaled(GetDpiForWindow(item.hwndItem) as i32),
                |p| p.dpi,
            );
            let mut width = render::width(s, dpi);
            while width > w - 10 && dpi > 20 {
                dpi = (dpi * (w - 10) / width).max(20);
                width = render::width(s, dpi);
            }
            let height = placement.map_or(32 * dpi / 96, |p| p.height).min(h);
            render::draw(
                render::Surface {
                    w: width,
                    h: height,
                    dpi,
                    vertical: false,
                },
                s,
                &v,
                light,
                |src| {
                    AlphaBlend(
                        mem,
                        (w - width) / 2,
                        (h - height) / 2,
                        width,
                        height,
                        src,
                        0,
                        0,
                        width,
                        height,
                        render::BLEND,
                    );
                },
            );
        } else {
            SetTextColor(mem, if light { 0 } else { 0xffffff });
            SetBkMode(mem, TRANSPARENT as _);
            let mut area = r;
            DrawTextW(
                mem,
                wide(s.tr("Все показатели скрыты", "All meters hidden")).as_ptr(),
                -1,
                &mut area,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER,
            );
        }
        BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}
fn paint(item: &DRAWITEMSTRUCT) {
    let s = DRAFT.with_borrow(Clone::clone);
    let light = s.light.unwrap_or_else(system_light);
    if item.CtlID == 300 {
        return preview(item, &s, light);
    }
    if !(320..=324).contains(&item.CtlID) {
        return;
    }
    let i = (item.CtlID - 320) as usize;
    let color = render::palette(&s, light)[i];
    unsafe {
        let dc = item.hDC;
        let mut area = item.rcItem;
        fill(
            dc,
            area,
            if item.itemState & 1 != 0 {
                0xdedede
            } else {
                0xffffff
            },
        );
        let gap = area.bottom / 4;
        let swatch = RECT {
            left: gap,
            top: gap,
            right: area.bottom - gap,
            bottom: area.bottom - gap,
        };
        fill(dc, swatch, color);
        area.left = area.bottom;
        SetTextColor(dc, 0x231e19);
        SetBkMode(dc, TRANSPARENT as _);
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
        let old = SelectObject(dc, font as _);
        DrawTextW(
            dc,
            wide(
                [
                    "CPU",
                    "RAM",
                    s.tr("Приём", "Download"),
                    s.tr("Отдача", "Upload"),
                    "VRAM",
                ][i],
            )
            .as_ptr(),
            -1,
            &mut area,
            DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(dc, old);
        if item.itemState & 16 != 0 {
            DrawFocusRect(dc, &item.rcItem);
        }
    }
}
fn choose(h: HWND, i: usize) {
    let mut custom = [0xffffff; 16];
    let mut data = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as _,
        hwndOwner: h,
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        rgbResult: DRAFT
            .with_borrow(|s| render::palette(s, s.light.unwrap_or_else(system_light))[i]),
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut data) } != 0 {
        DRAFT.with_borrow_mut(|s| {
            if i == 4 {
                s.gpu_color = Some(data.rgbResult)
            } else {
                s.colors[i] = Some(data.rgbResult)
            }
        })
    }
}
const SIZES: [i32; 5] = [80, 90, 100, 110, 125];
thread_local! {static ADAPTERS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
fn devices(h: HWND, s: &Settings) {
    let data = APP.with_borrow(|a| a.as_ref().unwrap().stats.clone());
    let mut entries = vec![
        (
            String::new(),
            format!(
                "{} · {}",
                s.tr("Авто", "Auto"),
                data.interface("", s.english)
            ),
        ),
        ("*".into(), data.interface("*", s.english)),
    ];
    for a in &data.3.adapters {
        let suffix = if a.up {
            ""
        } else {
            s.tr(" (отключён)", " (offline)")
        };
        entries.push((a.key.clone(), format!("{}{suffix}", a.name)));
    }
    if !entries.iter().any(|(key, _)| key == &s.adapter) {
        entries.push((s.adapter.clone(), s.tr("Недоступен", "Unavailable").into()));
    }
    let keys = entries
        .iter()
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    let selected = keys.iter().position(|key| key == &s.adapter).unwrap_or(0);
    ADAPTERS.set(keys);
    unsafe {
        SendDlgItemMessageW(h, 350, CB_RESETCONTENT, 0, 0);
        for (_, label) in entries {
            SendDlgItemMessageW(h, 350, CB_ADDSTRING, 0, wide(&label).as_ptr() as _);
        }
        SendDlgItemMessageW(h, 350, CB_SETCURSEL, selected, 0);
        let gpu = if data.3.gpu.is_empty() {
            s.tr("VRAM недоступна", "VRAM unavailable")
        } else {
            &data.3.gpu
        };
        SetDlgItemTextW(h, 410, wide(gpu).as_ptr());
    }
}
fn translate(h: HWND, s: &Settings) {
    unsafe {
        SetWindowTextW(
            h,
            wide(s.tr(
                "MySysMon Meters  •  Настройки",
                "MySysMon Meters  •  Settings",
            ))
            .as_ptr(),
        );
        for (id, ru, en) in [
            (400, "Предпросмотр", "Live preview"),
            (401, "Обновление", "Refresh interval"),
            (402, "Размер", "Size"),
            (403, "Язык / Language", "Language / Язык"),
            (404, "Цвета показателей", "Meter colors"),
            (405, "Подпись CPU", "CPU label"),
            (406, "Подпись RAM", "RAM label"),
            (409, "Подпись VRAM", "VRAM label"),
            (407, "Порядок", "Order"),
            (408, "Отступы", "Gaps"),
            (312, "Сеть", "Network"),
            (313, "График приёма", "Download graph"),
            (314, "График отдачи", "Upload graph"),
            (322, "Приём", "Download"),
            (323, "Отдача", "Upload"),
            (330, "Автоцвета", "Auto colors"),
            (1, "Сохранить", "Save"),
            (2, "Отмена", "Cancel"),
        ] {
            SetDlgItemTextW(h, id, wide(s.tr(ru, en)).as_ptr());
        }
        devices(h, s);
        let names = ["CPU", "RAM", s.tr("Сеть", "Net"), "", "VRAM"];
        SendDlgItemMessageW(h, 306, CB_RESETCONTENT, 0, 0);
        for n in 0..if s.vram { 24 } else { 6 } {
            let mut tmp = s.clone();
            tmp.order = n;
            let title = tmp
                .order()
                .into_iter()
                .filter(|i| *i != 4 || s.vram)
                .map(|i| names[i])
                .collect::<Vec<_>>()
                .join(" · ");
            SendDlgItemMessageW(h, 306, CB_ADDSTRING, 0, wide(&title).as_ptr() as _);
        }
        SendDlgItemMessageW(
            h,
            306,
            CB_SETCURSEL,
            s.order % if s.vram { 24 } else { 6 },
            0,
        );
        for (i, id) in [(0, 301), (1, 303), (4, 351)] {
            SendDlgItemMessageW(h, id, CB_RESETCONTENT, 0, 0);
            for (ru, en) in [
                ("Кольцо", "Gauge"),
                ("Круговая диаграмма", "Pie chart"),
                ("Компактный текст", "Compact text"),
                ("Подробный текст", "Detailed text"),
                ("График истории", "History graph"),
            ] {
                SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(s.tr(ru, en)).as_ptr() as _);
            }
            SendDlgItemMessageW(h, id, CB_SETCURSEL, s.style(i), 0);
        }
        SendDlgItemMessageW(h, 302, CB_RESETCONTENT, 0, 0);
        for ms in TIMES {
            SendDlgItemMessageW(
                h,
                302,
                CB_ADDSTRING,
                0,
                wide(&format!("{ms} {}", s.tr("мс", "ms"))).as_ptr() as _,
            );
        }
        SendDlgItemMessageW(
            h,
            302,
            CB_SETCURSEL,
            TIMES.iter().position(|v| *v == s.interval).unwrap_or(2),
            0,
        );
    }
}
extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SendMessageW(h, WM_SETICON, 0, icon() as _);
                let s = DRAFT.with_borrow(Clone::clone);
                translate(h, &s);
                for i in 0..3 {
                    let id = 340 + i as i32;
                    SendDlgItemMessageW(h, id, 0xC5, 16, 0); // EM_SETLIMITTEXT
                    SetDlgItemTextW(h, id, wide(s.label([0, 1, 4][i])).as_ptr());
                    for gap in 0..=20 {
                        SendDlgItemMessageW(
                            h,
                            307 + i as i32,
                            CB_ADDSTRING,
                            0,
                            wide(&gap.to_string()).as_ptr() as _,
                        );
                    }
                    SendDlgItemMessageW(h, 307 + i as i32, CB_SETCURSEL, s.gap(i) as usize, 0);
                }
                for n in SIZES {
                    SendDlgItemMessageW(
                        h,
                        304,
                        CB_ADDSTRING,
                        0,
                        wide(&format!("{n}%")).as_ptr() as _,
                    );
                }
                SendDlgItemMessageW(
                    h,
                    304,
                    CB_SETCURSEL,
                    SIZES.iter().position(|n| *n == s.size).unwrap_or(2),
                    0,
                );
                for lang in ["Русский", "English"] {
                    SendDlgItemMessageW(h, 305, CB_ADDSTRING, 0, wide(lang).as_ptr() as _);
                }
                SendDlgItemMessageW(h, 305, CB_SETCURSEL, s.english as usize, 0);
                for (i, on) in [s.cpu, s.ram, s.network, s.charts[0], s.charts[1], s.vram]
                    .into_iter()
                    .enumerate()
                {
                    SendDlgItemMessageW(h, 310 + i as i32, BM_SETCHECK, on as _, 0);
                }
            }
            WM_APP => {
                if wp == 1 {
                    devices(h, &DRAFT.with_borrow(Clone::clone));
                }
                InvalidateRect(GetDlgItem(h, 300), null_mut(), 0);
            }
            WM_DRAWITEM if lp != 0 => paint(&*(lp as *const DRAWITEMSTRUCT)),
            WM_CLOSE => {
                EndDialog(h, 2);
            }
            WM_COMMAND => {
                let id = (wp & 65535) as i32;
                match id {
                    1 | 2 => {
                        EndDialog(h, id as _);
                        return 1;
                    }
                    340..=342 if wp >> 16 == 0x300 => {
                        // EN_CHANGE
                        let mut buf = [0u16; 17];
                        let len = GetDlgItemTextW(h, id, buf.as_mut_ptr(), 17);
                        DRAFT.with_borrow_mut(|s| {
                            let text = String::from_utf16_lossy(&buf[..len as usize]);
                            if id == 342 {
                                s.gpu_label = text
                            } else {
                                s.labels[(id - 340) as usize] = text
                            }
                        });
                    }
                    301..=309 | 350 | 351 if wp >> 16 == 1 => {
                        let n = SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize;
                        DRAFT.with_borrow_mut(|s| match id {
                            301 => {
                                s.ram_mode = Some(s.style(1));
                                s.mode = n.min(4)
                            }
                            303 => s.ram_mode = Some(n.min(4)),
                            302 => {
                                if let Some(t) = TIMES.get(n) {
                                    s.interval = *t
                                }
                            }
                            304 => {
                                if let Some(t) = SIZES.get(n) {
                                    s.size = *t
                                }
                            }
                            305 => s.english = n == 1,
                            306 => s.order = n.min(23),
                            309 => s.third_gap = n.min(20) as i32,
                            350 => ADAPTERS.with_borrow(|keys| {
                                if let Some(key) = keys.get(n) {
                                    s.adapter = key.clone()
                                }
                            }),
                            351 => s.gpu_mode = n.min(4),
                            _ => s.gaps[(id - 307) as usize] = n.min(20) as i32,
                        });
                        if id == 305 {
                            translate(h, &DRAFT.with_borrow(Clone::clone));
                        }
                    }
                    310..=315 => {
                        let on = SendDlgItemMessageW(h, id, BM_GETCHECK, 0, 0) == 1;
                        DRAFT.with_borrow_mut(|s| match id {
                            310 => s.cpu = on,
                            311 => s.ram = on,
                            312 => s.network = on,
                            315 => s.vram = on,
                            _ => s.charts[(id - 313) as usize] = on,
                        });
                        if id == 315 {
                            translate(h, &DRAFT.with_borrow(Clone::clone));
                        }
                    }
                    320..=324 => choose(h, (id - 320) as usize),
                    330 => DRAFT.with_borrow_mut(|s| {
                        s.colors = [None; 4];
                        s.gpu_color = None;
                    }),
                    _ => return 0,
                }
                for n in [300, 320, 321, 322, 323, 324] {
                    InvalidateRect(GetDlgItem(h, n), null_mut(), 0);
                }
            }
            _ => return 0,
        }
        1
    }
}
