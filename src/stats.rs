use std::{sync::mpsc::SyncSender, thread, time::Duration, time::Instant};
use windows_sys::Win32::{
    Foundation::FILETIME,
    NetworkManagement::IpHelper::*,
    System::{SystemInformation::*, Threading::GetSystemTimes},
};

#[derive(Default, Clone, PartialEq)]
pub struct Stats(pub [String; 5], pub [u32; 5], pub History, pub Devices);
#[derive(Default, Clone, PartialEq)]
pub struct Devices {
    pub adapters: Vec<Adapter>,
    pub gpu: String,
}
#[derive(Default, Clone, PartialEq)]
pub struct Adapter {
    pub key: String,
    pub name: String,
    pub auto: bool,
    pub up: bool,
    history: [[u64; 32]; 2],
    sample: Sample,
}
impl Stats {
    pub fn select(&mut self, key: &str) {
        let mut totals = [[0u64; 32]; 2];
        for adapter in &self.3.adapters {
            if !adapter.up
                || !(match key {
                    "" => adapter.auto,
                    "*" => true,
                    _ => adapter.key == key,
                })
            {
                continue;
            }
            for (dst, src) in totals
                .iter_mut()
                .flatten()
                .zip(adapter.history.iter().flatten())
            {
                *dst = dst.saturating_add(*src);
            }
        }
        self.2[2..4].copy_from_slice(&totals);
        self.0[2] = format!("↓ {}/s", bytes(totals[0][31]));
        self.0[3] = format!("↑ {}/s", bytes(totals[1][31]));
    }
    pub fn interface(&self, key: &str, en: bool) -> String {
        if key == "*" {
            return if en {
                "All interfaces"
            } else {
                "Все интерфейсы"
            }
            .into();
        }
        self.3
            .adapters
            .iter()
            .find(|a| if key.is_empty() { a.auto } else { a.key == key })
            .map(|a| a.name.clone())
            .unwrap_or_else(|| {
                if en {
                    "Unavailable"
                } else {
                    "Недоступен"
                }
                .into()
            })
    }
}

pub type History = [[u64; 32]; 5];
use std::sync::atomic::{AtomicU64, Ordering};
static DELAY: AtomicU64 = AtomicU64::new(750);
pub fn set_interval(ms: u64) {
    DELAY.store(ms.clamp(250, 5000), Ordering::Relaxed)
}

fn bytes(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024. || unit == "TB" {
            return if unit == "B" || v >= 100. {
                format!("{v:.0} {unit}")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1024.;
    }
    unreachable!()
}
fn cpu(busy: u64, total: u64) -> String {
    format!(
        "CPU {:.0}%",
        100. * busy.min(total) as f64 / total.max(1) as f64
    )
}
fn ram(used: u64, total: u64) -> String {
    let gb = 1073741824.;
    format!("RAM {:.1}/{:.0} GB", used as f64 / gb, total as f64 / gb)
}
type Sample = (u32, u64, u64);
fn rate(old: Option<Sample>, new: Option<Sample>, seconds: f64) -> (u64, u64) {
    match (old, new) {
        (Some((i, a, b)), Some((j, c, d))) if i == j && seconds > 0. => (
            (c.saturating_sub(a) as f64 / seconds) as u64,
            (d.saturating_sub(b) as f64 / seconds) as u64,
        ),
        _ => (0, 0),
    }
}
fn name(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())])
}
fn network(old: &[Adapter], seconds: f64) -> Vec<Adapter> {
    unsafe {
        let mut index = 0;
        GetBestInterface(u32::from_ne_bytes([8, 8, 8, 8]), &mut index);
        let mut table = std::ptr::null_mut();
        if GetIfTable2(&mut table) != 0 {
            return Vec::new();
        }
        let rows = std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        let mut list: Vec<_> = rows
            .iter()
            .filter(|row| row.Type != 24)
            .map(|row| {
                let g = row.InterfaceGuid;
                let key = format!(
                    "{:08x}{:04x}{:04x}{:016x}",
                    g.data1,
                    g.data2,
                    g.data3,
                    u64::from_be_bytes(g.data4)
                );
                let sample = (row.InterfaceIndex, row.InOctets, row.OutOctets);
                let up = row.OperStatus == 1;
                let prev = old.iter().find(|a| a.key == key && a.up && up);
                let (d, u) = rate(prev.map(|a| a.sample), Some(sample), seconds);
                let mut history = prev.map(|a| a.history).unwrap_or_default();
                for (series, value) in history.iter_mut().zip([d, u]) {
                    series.rotate_left(1);
                    series[31] = value;
                }
                Adapter {
                    key,
                    name: name(&row.Alias),
                    auto: row.InterfaceIndex == index,
                    up,
                    history,
                    sample,
                }
            })
            .collect();
        FreeMibTable(table.cast());
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }
}
use windows_sys::Win32::Foundation::LUID;
unsafe extern "C" {
    fn meter_gpu(id: *mut LUID, capacity: *mut u64, name: *mut u16) -> bool;
    fn meter_resident(id: LUID, used: *mut u64) -> bool;
}
#[derive(Default)]
struct Gpu {
    id: LUID,
    capacity: u64,
    title: String,
}
impl Gpu {
    fn detect() -> Self {
        let mut card = Self::default();
        let mut buf = [0; 128];
        if unsafe { meter_gpu(&mut card.id, &mut card.capacity, buf.as_mut_ptr()) } {
            card.title = name(&buf)
        }
        card
    }
    fn read(&self) -> Option<(String, u32)> {
        let mut used = 0;
        if self.capacity == 0 || !unsafe { meter_resident(self.id, &mut used) } {
            return None;
        }
        let (unit, div) = if self.capacity < 1 << 30 {
            ("MB", 1048576.)
        } else {
            ("GB", 1073741824.)
        };
        let a = used as f64 / div;
        let b = self.capacity as f64 / div;
        let text = if unit == "MB" {
            format!("VRAM {a:.0}/{b:.0} MB")
        } else {
            format!("VRAM {a:.1}/{b:.1} GB")
        };
        Some((
            text,
            (100. * used as f64 / self.capacity as f64)
                .round()
                .min(100.) as u32,
        ))
    }
}
#[test]
fn gpu_probe() {
    let card = Gpu::detect();
    if let Some((text, pct)) = card.read() {
        assert!(card.capacity > 0 && pct <= 100 && text.starts_with("VRAM "));
    }
    assert!(Gpu::default().read().is_none());
}
#[test]
fn adapter_choices() {
    let mut stats = Stats::default();
    stats.3.adapters = vec![
        Adapter {
            key: "wifi".into(),
            auto: true,
            up: true,
            history: [[10; 32], [1; 32]],
            ..Default::default()
        },
        Adapter {
            key: "lan".into(),
            up: true,
            history: [[20; 32], [2; 32]],
            ..Default::default()
        },
        Adapter {
            key: "offline".into(),
            history: [[70; 32]; 2],
            ..Default::default()
        },
    ];
    for (key, expected) in [("", 10), ("*", 30), ("lan", 20), ("absent", 0)] {
        stats.select(key);
        assert_eq!(stats.2[2], [expected; 32]);
        assert_eq!(stats.2[3], [expected / 10; 32]);
    }
}
fn times() -> Option<(u64, u64)> {
    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    (unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0)
        .then(|| (ticks(idle), ticks(kernel) + ticks(user)))
}
pub fn collect(tx: SyncSender<Stats>) {
    let mut history: History = Default::default();
    let mut last = times();
    let mut net = network(&[], 1.);
    let mut card = Gpu::detect();
    let mut detected = Instant::now();
    let mut at = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(DELAY.load(Ordering::Relaxed)));
        let now = times();
        let mut percent = [0; 5];
        let load = match (last, now) {
            (Some((i, t)), Some((j, u))) => {
                let total = u.saturating_sub(t);
                let busy = total.saturating_sub(j.saturating_sub(i));
                percent[0] = (100. * busy as f64 / total.max(1) as f64).round() as u32;
                cpu(busy, total)
            }
            _ => "CPU —".into(),
        };
        last = now;
        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as _,
            ..Default::default()
        };
        let memory = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            percent[1] = (100. * (mem.ullTotalPhys - mem.ullAvailPhys) as f64
                / mem.ullTotalPhys as f64)
                .round() as u32;
            ram(mem.ullTotalPhys - mem.ullAvailPhys, mem.ullTotalPhys)
        } else {
            "RAM —".into()
        };
        net = network(&net, at.elapsed().as_secs_f64());
        at = Instant::now();
        if detected.elapsed().as_secs() >= 30 {
            card = Gpu::detect();
            detected = Instant::now();
        }
        let (gpu, pct) = card.read().unwrap_or_else(|| ("VRAM —".into(), 0));
        percent[4] = pct;
        for i in [0, 1, 4] {
            history[i].rotate_left(1);
            history[i][31] = u64::from(percent[i]);
        }
        if tx
            .send(Stats(
                [load, memory, String::new(), String::new(), gpu],
                percent,
                history,
                Devices {
                    adapters: net.clone(),
                    gpu: card.title.clone(),
                },
            ))
            .is_err()
        {
            break;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units() {
        for (n, s) in [
            (0, "0 B"),
            (1024, "1.0 KB"),
            (1572864, "1.5 MB"),
            (1 << 30, "1.0 GB"),
        ] {
            assert_eq!(bytes(n), s)
        }
    }
    #[test]
    fn display() {
        assert_eq!(cpu(1, 4), "CPU 25%");
        assert_eq!(ram(3 << 29, 8 << 30), "RAM 1.5/8 GB")
    }
    #[test]
    fn speed() {
        assert_eq!(rate(Some((1, 10, 20)), Some((1, 15, 30)), 0.5), (10, 20))
    }
    #[test]
    fn reset() {
        assert_eq!(rate(Some((1, u64::MAX, 9)), Some((1, 2, 1)), 1.), (0, 0))
    }
    #[test]
    fn missing() {
        assert_eq!(rate(Some((2, 1, 1)), None, 1.), (0, 0));
        assert_eq!(rate(Some((2, 1, 1)), Some((3, 200, 300)), 1.), (0, 0))
    }
}
