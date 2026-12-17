use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut rgba = Vec::new();
    // A folded white wing on a rounded ultramarine tile.
    let n = 64usize;
    for y in 0..n {
        for x in 0..n {
            let mut sums = [0usize; 4];
            for a in 0..4 {
                for b in 0..4 {
                    let (u, v) = (x as f32 + a as f32 / 4.0, y as f32 + b as f32 / 4.0);
                    let edge = |t: f32| ((t - 31.5).abs() - 15.5).max(0.0);
                    if edge(u).powi(2) + edge(v).powi(2) > 16.0 * 16.0 {
                        continue;
                    }
                    let p = u + v * 0.49;
                    let c = if (17.0..25.0).contains(&v) && (30.0..61.0).contains(&p) {
                        [255, 255, 255]
                    } else if (30.0..37.0).contains(&v) && (30.0..51.0).contains(&p) {
                        [232, 245, 255]
                    } else if (42.0..49.0).contains(&v) && (30.0..41.0).contains(&p) {
                        [158, 218, 255]
                    } else {
                        [(39.0 + u * 0.78) as usize, (108.0 - v * 0.63) as usize, 237]
                    };
                    for i in 0..3 {
                        sums[i] += c[i];
                    }
                    sums[3] += 1;
                }
            }
            for i in 0..3 {
                rgba.push((sums[i] / sums[3].max(1)) as u8);
            }
            rgba.push((sums[3] * 255 / 16) as u8);
        }
    }
    fs::write(dir.join("icon.rgba"), &rgba).unwrap();
    let mut ico = vec![0u8, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for a in [
        40u32 + 64 * 64 * 4 + 64 * 8,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        64 * 64 * 4,
        0,
        0,
        0,
        0,
    ] {
        ico.extend_from_slice(&a.to_le_bytes());
    }
    for row in rgba.chunks_exact(n * 4).rev() {
        for px in row.as_chunks::<4>().0 {
            ico.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    ico.resize(ico.len() + 64 * 8, 0);
    fs::write(dir.join("app.ico"), ico).unwrap();
    fs::write(dir.join("app.rc"), "1 ICON \"app.ico\"\n").unwrap();
    let root = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|p| p.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max();
    if let Some(rc) = rc
        && Command::new(rc)
            .current_dir(&dir)
            .args(["/nologo", "app.rc"])
            .status()
            .is_ok_and(|s| s.success())
    {
        println!("cargo:rustc-link-arg={}", dir.join("app.res").display());
    }
}
