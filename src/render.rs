use super::*;
fn font(height: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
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
            ANTIALIASED_QUALITY as _,
            0,
            w!("Segoe UI Semibold"),
        )
    }
}

fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}
fn measure(text: &str, height: i32) -> i32 {
    thread_local! {static CACHE:RefCell<Vec<(String,i32,i32)>>=const{RefCell::new(Vec::new())};}
    CACHE.with_borrow_mut(|cache| {
        if let Some((_, _, width)) = cache.iter().find(|(s, h, _)| s == text && *h == height) {
            return *width;
        }
        let width = text_width(text, height);
        if cache.len() >= 32 {
            cache.clear()
        }
        cache.push((text.to_owned(), height, width));
        width
    })
}
fn text_width(text: &str, height: i32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let f = font(height);
        let prev = SelectObject(dc, f);
        let value = wide(text);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(dc, value.as_ptr(), (value.len() - 1) as i32, &mut size);
        SelectObject(dc, prev);
        DeleteObject(f);
        DeleteDC(dc);
        size.cx + 2
    }
}
fn columns(s: &Settings, dpi: i32) -> [i32; 5] {
    let scale = |v| px(v, dpi);
    std::array::from_fn(|i| {
        if i == 3 || !s.enabled()[i] {
            return 0;
        }
        if i == 2 {
            return scale(80)
                + if s.charts.contains(&true) {
                    scale(50)
                } else {
                    0
                };
        }
        let mode = s.style(i);
        let label = measure(s.label(i), scale(if mode == 3 { 13 } else { 11 }));
        let side = label.max(scale(36));
        match mode {
            0 => scale(2) + 2 * scale(13) + scale(2) + label,
            1 => scale(30) + side,
            2 => side,
            3 => {
                label + if label > 0 { scale(3) } else { 0 } + scale(if i == 0 { 37 } else { 108 })
            }
            _ => scale(51) + side,
        }
    })
}
fn gap_total(s: &Settings, dpi: i32) -> i32 {
    let count = [s.cpu, s.ram, s.network, s.vram]
        .into_iter()
        .filter(|v| *v)
        .count();
    (0..count.saturating_sub(1))
        .map(|k| px(s.gap(k), dpi))
        .sum()
}
pub fn width(s: &Settings, dpi: i32) -> i32 {
    columns(s, dpi).iter().sum::<i32>() + gap_total(s, dpi)
}
pub fn vertical_height(s: &Settings, dpi: i32) -> i32 {
    px(31, dpi) * (s.cpu as i32 + s.ram as i32 + s.network as i32 + s.vram as i32)
        + gap_total(s, dpi)
}
pub fn palette(s: &Settings, light: bool) -> [u32; 5] {
    let defaults = if light {
        [0xAA5200, 0x97266B, 0x875400, 0x306600]
    } else {
        [0xFFCA78, 0xFFAFF0, 0xC2EB71, 0x70C8FF]
    };
    std::array::from_fn(|i| {
        if i == 4 {
            s.gpu_color
                .unwrap_or(if light { 0x604300 } else { 0x97eaff })
        } else {
            s.colors[i].unwrap_or(defaults[i])
        }
    })
}
fn rgba(c: u32, a: u32) -> u32 {
    let channel = |v: u32| (v & 255) * a / 255;
    a << 24 | channel(c) << 16 | channel(c >> 8) << 8 | channel(c >> 16)
}
pub const BLEND: BLENDFUNCTION = BLENDFUNCTION {
    BlendOp: 0,
    BlendFlags: 0,
    SourceConstantAlpha: 255,
    AlphaFormat: 1,
};
pub fn show(h: HWND, p: Place, s: &Settings, v: &Stats, light: bool) {
    draw(
        Surface {
            w: p.width,
            h: p.height,
            dpi: p.dpi,
            vertical: p.vertical,
        },
        s,
        v,
        light,
        |dc| unsafe {
            if UpdateLayeredWindow(
                h,
                null_mut(),
                &POINT { x: p.x, y: p.y },
                &SIZE {
                    cx: p.width,
                    cy: p.height,
                },
                dc,
                &POINT::default(),
                0,
                &BLEND,
                ULW_ALPHA,
            ) == 0
            {
                error("UpdateLayeredWindow")
            }
        },
    )
}
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    pub vertical: bool,
}
pub fn draw(surface: Surface, s: &Settings, v: &Stats, light: bool, output: impl FnOnce(HDC)) {
    let Surface {
        w,
        h,
        dpi,
        vertical,
    } = surface;
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut ptr = null_mut();
        let dc = CreateCompatibleDC(null_mut());
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if bmp.is_null() || dc.is_null() {
            error("DIB");
            DeleteDC(dc);
            DeleteObject(bmp);
            return;
        }
        let old = SelectObject(dc, bmp);
        PatBlt(dc, 0, 0, w, h, BLACKNESS);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0xffffff);
        let scale = |n: i32| (n * dpi + 48) / 96;
        let font = |n| font(scale(n));
        let normal = font(13);
        let small = font(11);
        let middle = font(12);
        let prev = SelectObject(dc, normal);
        let colors = palette(s, light);
        let mut masks = Vec::new();
        let mut rings = Vec::new();
        let mut graphs = Vec::new();
        let mut aligned = |text: &str, r: RECT, f: HFONT, c: u32, align: u32| {
            SelectObject(dc, f);
            let mut area = r;
            DrawTextW(
                dc,
                wide(text).as_ptr(),
                -1,
                &mut area,
                align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            masks.push((r, c));
        };
        let mut left = 0;
        let mut top = 0;
        let widths = columns(s, dpi);
        let mut shown = 0;
        for i in s.order() {
            let cw = widths[i];
            if cw == 0 {
                continue;
            }
            if shown > 0 {
                let gap = scale(s.gap(shown - 1));
                if vertical { top += gap } else { left += gap }
            }
            shown += 1;
            let right = if vertical { w } else { left + cw };
            let bottom = if vertical { top + scale(31) } else { h };
            let r = RECT {
                left,
                top,
                right,
                bottom,
            };
            let mid = (bottom + top) / 2;
            let upper = RECT { bottom: mid, ..r };
            let lower = RECT { top: mid, ..r };
            let color = colors[i];
            let ink = if light { 0x282320 } else { 0xFFF9F5 };
            if i == 2 {
                for (j, area) in [upper, lower].into_iter().enumerate() {
                    let split = if !vertical && s.charts.contains(&true) {
                        left + scale(50)
                    } else {
                        left
                    };
                    if !vertical && s.charts[j] {
                        graphs.push((
                            RECT {
                                right: split,
                                ..area
                            },
                            2 + j,
                        ));
                    }
                    let number = split + scale(14);
                    let f = if vertical { small } else { middle };
                    aligned(
                        ["↓", "↑"][j],
                        RECT {
                            left: split,
                            right: number,
                            ..area
                        },
                        f,
                        colors[2 + j],
                        DT_CENTER,
                    );
                    let value = v.0[2 + j].split_once(' ').map_or("", |(_, rest)| rest);
                    aligned(
                        value,
                        RECT {
                            left: number,
                            ..area
                        },
                        f,
                        colors[2 + j],
                        DT_LEFT,
                    );
                }
            } else {
                let mut label =
                    |text: &str, r: RECT, f: HFONT, c: u32| aligned(text, r, f, c, DT_CENTER);
                let name = s.label(i);
                let value_area = if name.is_empty() { r } else { lower };
                let pct = v.1[i];
                if i == 4 && v.0[4].ends_with('—') {
                    label(format!("{name} —").trim(), r, small, color);
                } else {
                    match s.style(i) {
                        4 if !vertical => {
                            let split = left + scale(51);
                            graphs.push((RECT { right: split, ..r }, i));
                            label(
                                name,
                                RECT {
                                    left: split,
                                    ..upper
                                },
                                small,
                                color,
                            );
                            label(
                                &format!("{pct}%"),
                                RECT {
                                    left: split,
                                    ..value_area
                                },
                                normal,
                                ink,
                            );
                        }
                        0 | 1 if !vertical || w >= scale(60) => {
                            let radius = (scale(13)).min((bottom - top) / 2 - 1);
                            let center = left + scale(2) + radius;
                            rings.push((center, mid, radius, pct, color, s.style(i) == 1));
                            let side = RECT {
                                left: center + radius + scale(2),
                                ..r
                            };
                            if s.style(i) == 0 {
                                label(
                                    &pct.to_string(),
                                    RECT {
                                        right: center + radius,
                                        left: center - radius,
                                        ..r
                                    },
                                    if pct == 100 { small } else { middle },
                                    ink,
                                );
                                label(name, side, small, color);
                            } else {
                                label(
                                    name,
                                    RECT {
                                        bottom: mid,
                                        ..side
                                    },
                                    small,
                                    color,
                                );
                                label(
                                    &format!("{pct}%"),
                                    RECT {
                                        top: value_area.top,
                                        ..side
                                    },
                                    normal,
                                    ink,
                                );
                            }
                        }
                        3 if !vertical => {
                            let raw = v.0[i].split_once(' ').map_or("", |(_, rest)| rest);
                            label(format!("{name} {raw}").trim(), r, normal, color)
                        }
                        _ => {
                            label(name, upper, small, color);
                            label(&format!("{pct}%"), value_area, normal, ink);
                        }
                    }
                }
            }
            if vertical { top = bottom } else { left = right }
        }
        // GDI produces a grayscale coverage mask. Convert it to premultiplied BGRA.
        GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(ptr.cast::<u32>(), (w * h) as usize);
        for (r, color) in masks {
            for y in r.top.max(0)..r.bottom.min(h) {
                for x in r.left.max(0)..r.right.min(w) {
                    let pix = &mut pixels[(y * w + x) as usize];
                    *pix = rgba(color, *pix & 255);
                }
            }
        }
        for (cx, cy, r, pct, color, pie) in rings {
            for y in (cy - r).max(0)..(cy + r).min(h) {
                for x in (cx - r).max(0)..(cx + r).min(w) {
                    let dx = (x - cx) as f32 + 0.5;
                    let dy = (y - cy) as f32 + 0.5;
                    let d = dx.hypot(dy);
                    let radius = r as f32;
                    let outer = (radius + 0.5 - d).clamp(0., 1.);
                    let inner = if pie {
                        1.
                    } else {
                        (d - radius + scale(2) as f32 + 0.5).clamp(0., 1.)
                    };
                    let a = outer * inner;
                    if a > 0. {
                        let t =
                            dx.atan2(-dy).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                        let alpha = if t * 100. < pct as f32 { 255. } else { 65. };
                        pixels[(y * w + x) as usize] = rgba(color, (a * alpha) as u32);
                    }
                }
            }
        }
        for (area, i) in graphs {
            let data = &v.2[i];
            let peak = if i < 2 || i == 4 {
                100
            } else {
                data.iter().copied().max().unwrap_or(1).max(1)
            };
            let start = area.left + scale(2);
            let span = area.right.min(w) - start - scale(2);
            let floor = area.bottom.min(h) - scale(2);
            let amplitude = (floor - area.top - scale(2) - 1).max(0);
            let mut previous = None;
            for col in 0..span {
                let at = 31. * col as f64 / (span - 1).max(1) as f64;
                let k = at.floor() as usize;
                let sample =
                    data[k] as f64 * (1. - at.fract()) + data[(k + 1).min(31)] as f64 * at.fract();
                let line = sample / peak as f64 * amplitude as f64;
                // Cover the segment between adjacent columns, including sharp spikes.
                let from = previous.replace(line).unwrap_or(line);
                for y in 0..=amplitude {
                    let distance =
                        ((y as f64).clamp(from.min(line), from.max(line)) - y as f64).abs();
                    let alpha = if distance < 1.6 {
                        (255. * (1.6 - distance).min(1.)) as u32
                    } else if (y as f64) < line {
                        54
                    } else {
                        0
                    };
                    let row = floor - 1 - y;
                    if row >= 0 {
                        pixels[(row * w + start + col) as usize] = rgba(colors[i], alpha);
                    }
                }
            }
        }
        output(dc);
        SelectObject(dc, prev);
        for f in [normal, small, middle] {
            DeleteObject(f);
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrows_stay_fixed() {
        let s = Settings {
            cpu: false,
            ram: false,
            charts: [true, false],
            ..Default::default()
        };
        let capture = |text: &str| {
            let mut v = Stats::default();
            v.0[2] = format!("↓ {text}");
            v.0[3] = format!("↑ {text}");
            let mut arrow = vec![];
            let mut values = vec![];
            draw(
                Surface {
                    w: width(&s, 96),
                    h: 32,
                    dpi: 96,
                    vertical: false,
                },
                &s,
                &v,
                false,
                |dc| unsafe {
                    for y in 0..32 {
                        for x in 50..130 {
                            let pixel = GetPixel(dc, x, y);
                            if x < 64 {
                                arrow.push(pixel)
                            } else {
                                values.push(pixel)
                            }
                        }
                    }
                },
            );
            (arrow, values)
        };
        let a = capture("0 B/s");
        let b = capture("999 MB/s");
        assert!(a.0.chunks(14 * 16).all(|row| row.iter().any(|v| *v != 0)));
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
    }
    #[test]
    fn permutations_and_gaps() {
        let mut s = Settings {
            gaps: [0, 0],
            third_gap: 0,
            vram: true,
            ..Default::default()
        };
        let mut seen = std::collections::HashSet::new();
        let before = width(&s, 96);
        for n in 0..24 {
            s.order = n;
            assert!(seen.insert(s.order()));
            assert_eq!(width(&s, 96), before);
        }
        s.labels[1].clear();
        let after = width(&s, 96);
        assert!(after < before);
        s.gaps = [3, 8];
        s.third_gap = 5;
        assert_eq!(width(&s, 96), after + 16);
    }
    #[test]
    fn coverage() {
        assert_eq!(rgba(0xff, 128), 0x80800000);
        assert_eq!(rgba(0xffffff, 0), 0)
    }
    #[test]
    fn mixed_modes() {
        let s = Settings {
            mode: 4,
            ram_mode: Some(2),
            charts: [false, true],
            ..Default::default()
        };
        assert_eq!(width(&s, 96), 87 + 36 + 130 + 8);
    }
    #[test]
    fn old_settings() {
        let s: Settings = serde_json::from_str(r#"{"mode":1}"#).unwrap();
        assert_eq!(s.style(1), 1);
        assert_eq!(s.scaled(120), 120);
        assert_eq!(s.tr("ru", "en"), "ru");
    }
    #[test]
    fn compact() {
        let mut s = Settings::default();
        assert!(width(&s, 96) < 218);
        s.mode = 2;
        assert_eq!(width(&s, 96), 160);
        s.network = false;
        assert_eq!(width(&s, 96), 76)
    }
}
