use std::{sync::mpsc::SyncSender, thread, time::Duration, time::Instant};
use windows_sys::Win32::{
    Foundation::FILETIME,
    NetworkManagement::IpHelper::*,
    System::{SystemInformation::*, Threading::GetSystemTimes},
};

#[derive(Default, Clone, PartialEq)]
pub struct Stats(pub [String; 4], pub [u32; 2], pub History);
pub type History = [[u64; 32]; 4];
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
fn network() -> Option<Sample> {
    unsafe {
        let mut index = 0;
        if GetBestInterface(u32::from_ne_bytes([8, 8, 8, 8]), &mut index) != 0 {
            return None;
        }
        let mut row = MIB_IF_ROW2 {
            InterfaceIndex: index,
            ..Default::default()
        };
        (GetIfEntry2(&mut row) == 0).then_some((index, row.InOctets, row.OutOctets))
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
    let mut net = network();
    let mut at = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(DELAY.load(Ordering::Relaxed)));
        let now = times();
        let mut percent = [0; 2];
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
        let next = network();
        let (down, up) = rate(net, next, at.elapsed().as_secs_f64());
        at = Instant::now();
        net = next;
        for (series, value) in
            history
                .iter_mut()
                .zip([percent[0] as u64, percent[1] as u64, down, up])
        {
            series.rotate_left(1);
            series[31] = value;
        }
        if tx
            .send(Stats(
                [
                    load,
                    memory,
                    format!("↓ {}/s", bytes(down)),
                    format!("↑ {}/s", bytes(up)),
                ],
                percent,
                history,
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
