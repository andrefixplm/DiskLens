use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::f32::consts::PI;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn mix_rgb(c0: [f32; 3], c1: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        lerp(c0[0], c1[0], k),
        lerp(c0[1], c1[1], k),
        lerp(c0[2], c1[2], k),
    ]
}

fn over(dst: &mut [f32; 4], src_rgb: [f32; 3], src_a: f32) {
    let a = src_a.clamp(0.0, 1.0);
    if a <= 0.0001 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = src_rgb[0] * a + dst[0] * inv;
    dst[1] = src_rgb[1] * a + dst[1] * inv;
    dst[2] = src_rgb[2] * a + dst[2] * inv;
    dst[3] = a + dst[3] * inv;
}

/// Signed distance to a capsule arc along a circle of radius `r` between `a_start` and `a_start + sweep` (clockwise).
fn arc_sd(nx: f32, ny: f32, r: f32, a_start: f32, sweep: f32, half_w: f32) -> (f32, f32) {
    let dist = nx.hypot(ny);
    let ang = ny.atan2(nx);
    let rel = (ang - a_start).rem_euclid(2.0 * PI);

    if rel <= sweep {
        let d_arc = (dist - r).abs() - half_w;
        return (d_arc, (rel / sweep).clamp(0.0, 1.0));
    }

    // Distance to rounded endpoints
    let p0x = a_start.cos() * r;
    let p0y = a_start.sin() * r;
    let a_end = a_start + sweep;
    let p1x = a_end.cos() * r;
    let p1y = a_end.sin() * r;

    let d0 = (nx - p0x).hypot(ny - p0y) - half_w;
    let d1 = (nx - p1x).hypot(ny - p1y) - half_w;
    if d0 <= d1 {
        (d0, 0.0)
    } else {
        (d1, 1.0)
    }
}

/// Evaluates one sub-pixel sample at normalized coordinates `[-0.5, 0.5]` (premultiplied RGBA).
fn sample_orbital_icon(nx: f32, ny: f32, aa: f32) -> [f32; 4] {
    // Rounded squircle base (91% of canvas)
    let b = 0.455;
    let cr = 0.115;
    let qx = nx.abs() - (b - cr);
    let qy = ny.abs() - (b - cr);
    let sd_body = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - cr;

    let body_cov = smoothstep(aa, -aa, sd_body);
    if body_cov <= 0.0001 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let dist = nx.hypot(ny);
    let diag = (0.52 - (nx + ny) * 0.65).clamp(0.0, 1.0);
    let radial = (1.0 - dist / 0.56).clamp(0.0, 1.0);

    // Deep sapphire-obsidian body
    let c_void = [6.0 / 255.0, 11.0 / 255.0, 23.0 / 255.0];
    let c_top = [19.0 / 255.0, 34.0 / 255.0, 66.0 / 255.0];
    let c_glow = [14.0 / 255.0, 42.0 / 255.0, 74.0 / 255.0];
    let mut base = mix_rgb(c_void, c_top, diag * 0.85);
    base = mix_rgb(base, c_glow, radial * 0.45);

    // Subtle concentric radar grid halo inside the squircle
    let grid_ring_1 = (dist - 0.365).abs();
    let grid_alpha_1 = smoothstep(aa * 1.4, 0.0, grid_ring_1) * 0.18;
    base = mix_rgb(base, [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0], grid_alpha_1);

    let mut premul = [
        base[0] * body_cov,
        base[1] * body_cov,
        base[2] * body_cov,
        body_cov,
    ];

    // Specular 1px outer rim (brighter at top-left, subtle navy at bottom-right)
    let rim_t = smoothstep(0.0, -aa * 1.8, sd_body) * (1.0 - smoothstep(-aa * 1.6, -0.022, sd_body));
    let rim_col = mix_rgb(
        [27.0 / 255.0, 46.0 / 255.0, 82.0 / 255.0],
        [72.0 / 255.0, 198.0 / 255.0, 250.0 / 255.0],
        diag,
    );
    over(&mut premul, rim_col, rim_t * 0.72 * body_cov);

    // 270° recessed orbital track
    let r_ring = 0.275;
    let hw = 0.044;
    let a_start = 0.75 * PI;
    let total_sweep = 1.5 * PI;
    let (sd_track, _) = arc_sd(nx, ny, r_ring, a_start, total_sweep, hw + 0.008);
    let track_cov = smoothstep(aa, -aa, sd_track);
    over(
        &mut premul,
        [8.0 / 255.0, 14.0 / 255.0, 28.0 / 255.0],
        track_cov * 0.92 * body_cov,
    );

    // Soft cyan bloom behind active arc
    let cyan_sweep = 1.08 * PI;
    let (sd_cyan_raw, cyan_t) = arc_sd(nx, ny, r_ring, a_start, cyan_sweep, hw);
    let bloom = (-sd_cyan_raw.max(0.0) * 16.0).exp() * 0.28;
    if bloom > 0.002 {
        over(
            &mut premul,
            [34.0 / 255.0, 211.0 / 255.0, 238.0 / 255.0],
            bloom * body_cov,
        );
    }

    // Active Electric Cyan arc (~194°)
    let cyan_cov = smoothstep(aa, -aa, sd_cyan_raw);
    if cyan_cov > 0.001 {
        let c0 = [14.0 / 255.0, 165.0 / 255.0, 233.0 / 255.0];
        let c1 = [103.0 / 255.0, 232.0 / 255.0, 249.0 / 255.0];
        let col = mix_rgb(c0, c1, cyan_t);
        over(&mut premul, col, cyan_cov * body_cov);
    }

    // Hotspot Solar Amber arc (~60°)
    let amber_start = a_start + cyan_sweep + 0.08 * PI;
    let amber_sweep = 0.34 * PI;
    let (sd_amber, amber_t) = arc_sd(nx, ny, r_ring, amber_start, amber_sweep, hw);
    let amber_bloom = (-sd_amber.max(0.0) * 18.0).exp() * 0.24;
    if amber_bloom > 0.002 {
        over(
            &mut premul,
            [245.0 / 255.0, 158.0 / 255.0, 11.0 / 255.0],
            amber_bloom * body_cov,
        );
    }
    let amber_cov = smoothstep(aa, -aa, sd_amber);
    if amber_cov > 0.001 {
        let a0 = [245.0 / 255.0, 158.0 / 255.0, 11.0 / 255.0];
        let a1 = [253.0 / 255.0, 224.0 / 255.0, 71.0 / 255.0];
        let col = mix_rgb(a0, a1, amber_t);
        over(&mut premul, col, amber_cov * body_cov);
    }

    // Luminous endpoint pip on amber tip
    let tip_ang = amber_start + amber_sweep;
    let tip_d = (nx - tip_ang.cos() * r_ring).hypot(ny - tip_ang.sin() * r_ring) - 0.022;
    let tip_cov = smoothstep(aa, -aa, tip_d);
    over(
        &mut premul,
        [248.0 / 255.0, 252.0 / 255.0, 1.0],
        tip_cov * 0.95 * body_cov,
    );

    // Inner precision hairline ring
    let sd_inner_ring = (dist - 0.165).abs() - 0.006;
    let inner_ring_cov = smoothstep(aa, -aa, sd_inner_ring);
    over(
        &mut premul,
        [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0],
        inner_ring_cov * 0.55 * body_cov,
    );

    // Central optical aperture lens: soft glow + dark iris + bright core
    let core_halo = (-(dist - 0.04).max(0.0) * 14.0).exp() * 0.42;
    over(
        &mut premul,
        [34.0 / 255.0, 211.0 / 255.0, 238.0 / 255.0],
        core_halo * body_cov,
    );

    let iris_cov = smoothstep(aa, -aa, dist - 0.095);
    over(
        &mut premul,
        [10.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0],
        iris_cov * body_cov,
    );

    let iris_rim_cov = smoothstep(aa, -aa, (dist - 0.095).abs() - 0.008);
    over(
        &mut premul,
        [34.0 / 255.0, 211.0 / 255.0, 238.0 / 255.0],
        iris_rim_cov * 0.85 * body_cov,
    );

    let pupil_cov = smoothstep(aa, -aa, dist - 0.046);
    over(
        &mut premul,
        [224.0 / 255.0, 250.0 / 255.0, 1.0],
        pupil_cov * body_cov,
    );

    premul
}

fn render_orbital_icon(size: u32) -> RgbaImage {
    let mut img = RgbaImage::new(size, size);
    let ss = 4u32;
    let inv_ss = 1.0 / (ss as f32);
    let aa = (1.1 / size as f32).max(0.004);

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0_f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = (x as f32 + (sx as f32 + 0.5) * inv_ss) / (size as f32) - 0.5;
                    let fy = (y as f32 + (sy as f32 + 0.5) * inv_ss) / (size as f32) - 0.5;
                    let s = sample_orbital_icon(fx, fy, aa);
                    acc[0] += s[0];
                    acc[1] += s[1];
                    acc[2] += s[2];
                    acc[3] += s[3];
                }
            }
            let n = (ss * ss) as f32;
            let a = (acc[3] / n).clamp(0.0, 1.0);
            let (r, g, b) = if a > 0.001 {
                (
                    ((acc[0] / n) / a).clamp(0.0, 1.0),
                    ((acc[1] / n) / a).clamp(0.0, 1.0),
                    ((acc[2] / n) / a).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            img.put_pixel(
                x,
                y,
                Rgba([
                    (r * 255.0).round() as u8,
                    (g * 255.0).round() as u8,
                    (b * 255.0).round() as u8,
                    (a * 255.0).round() as u8,
                ]),
            );
        }
    }
    img
}

fn write_multi_ico(path: &Path, sizes: &[u32]) -> std::io::Result<RgbaImage> {
    let mut encoded: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    let mut img_256: Option<RgbaImage> = None;

    for &sz in sizes {
        let img = render_orbital_icon(sz);
        if sz == 256 {
            img_256 = Some(img.clone());
        }
        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(std::io::Error::other)?;
        encoded.push((sz, png_bytes));
    }

    let mut ico = Vec::new();
    // ICONDIR header (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    ico.extend_from_slice(&(encoded.len() as u16).to_le_bytes());

    let mut offset = 6 + encoded.len() * 16;
    for (sz, png_bytes) in &encoded {
        let dim: u8 = if *sz >= 256 { 0 } else { *sz as u8 };
        ico.push(dim); // width
        ico.push(dim); // height
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // color planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += png_bytes.len();
    }

    for (_, png_bytes) in encoded {
        ico.extend_from_slice(&png_bytes);
    }

    fs::write(path, ico)?;
    Ok(img_256.unwrap_or_else(|| render_orbital_icon(256)))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let assets_dir = manifest_dir.join("assets");
    fs::create_dir_all(&assets_dir).expect("failed to create app/assets directory");

    let ico_path = assets_dir.join("disklens.ico");
    let png_path = assets_dir.join("disklens_256.png");
    let rgba64_path = out_dir.join("icon_64.rgba");

    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let img_256 = write_multi_ico(&ico_path, &sizes).expect("failed to write disklens.ico");
    img_256
        .save(&png_path)
        .expect("failed to write disklens_256.png");

    let img_64 = render_orbital_icon(64);
    fs::write(&rgba64_path, img_64.as_raw()).expect("failed to write icon_64.rgba");

    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "DiskLens");
        res.set(
            "FileDescription",
            "DiskLens — Telemetria de Armazenamento & Dashboards",
        );
        res.set("LegalCopyright", "MIT License");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed to embed Windows icon: {err}");
        }
    }
}
