use std::{env, fs, path::PathBuf, process::Command};
fn icon() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 48, 64, 128];
    let mut head = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let mask = n.div_ceil(32) * 4 * n;
        let len = 40 + n * n * 4 + mask;
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend(len.to_le_bytes());
        head.extend((6 + 16 * sizes.len() as u32 + data.len() as u32).to_le_bytes());
        for v in [40, n, 2 * n, 0x200001, 0, 4 * n * n, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes())
        }
        for y in 0..n {
            for x in 0..n {
                let mut sum = [0u32; 3];
                let mut count = 0;
                for j in 0..4 {
                    for i in 0..4 {
                        let u = |k| (k as f32 + 0.5) / (2. * n as f32) - 1.;
                        let (x, y) = (u(4 * x + i), u(4 * y + j));
                        if (x.abs() - 0.54).max(0.).hypot((y.abs() - 0.54).max(0.)) > 0.45 {
                            continue;
                        }
                        let y = y + 0.09;
                        let t = (x * 0.8 + y * 0.6).clamp(0., 0.59);
                        let c = if x.hypot(y) < 0.14 || (x - t * 0.8).hypot(y - t * 0.6) < 0.077 {
                            [246, 251, 255]
                        } else if (x.hypot(y) - 0.668).abs() < 0.105 && y > -0.36 {
                            if x > 0.25 {
                                [81, 239, 188]
                            } else {
                                [68, 183, 255]
                            }
                        } else {
                            [16, 31, 57]
                        };
                        for k in 0..3 {
                            sum[k] += c[k]
                        }
                        count += 1;
                    }
                }
                for k in (0..3).rev() {
                    data.push((sum[k] / count.max(1)) as u8)
                }
                data.push((count * 255 / 16) as u8);
            }
        }
        data.resize(data.len() + mask as usize, 0);
    }
    head.extend(data);
    head
}
fn main() {
    println!("cargo:rerun-if-changed=src/gpu.cpp");
    cc::Build::new()
        .cpp(true)
        .file("src/gpu.cpp")
        .compile("gpu");
    println!("cargo:rustc-link-lib=dxgi");
    println!("cargo:rustc-link-lib=gdi32");
    println!("cargo:rerun-if-changed=meters.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("meters.ico"), icon()).unwrap();
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10");
    let sdk = fs::read_dir(kits.join("bin"))
        .unwrap()
        .flatten()
        .map(|d| d.path())
        .filter(|p| p.join("x64/rc.exe").exists())
        .max()
        .expect("Windows 10 SDK");
    let inc = kits.join("Include").join(sdk.file_name().unwrap());
    let res = out.join("meters.res");
    assert!(
        Command::new(sdk.join("x64/rc.exe"))
            .arg("/nologo")
            .arg("/i")
            .arg(inc.join("um"))
            .arg("/i")
            .arg(inc.join("shared"))
            .arg("/i")
            .arg(&out)
            .arg("/fo")
            .arg(&res)
            .arg("meters.rc")
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", res.display());
}
