// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! ZipCraft's original icon, drawn in code: a rounded mint tile with zipper
//! teeth and a pull. Used for the window (`main.rs`) and by `build.rs`, which
//! turns it into the Windows `.ico` embedded in `zipcraft.exe`.

/// Colour (RGBA) of the point (u, v) of the 64 × 64 design grid.
fn sample(u: f32, v: f32) -> [u8; 4] {
    const RADIUS: f32 = 12.0;
    let (cx, cy) = (u.clamp(RADIUS, 64.0 - RADIUS), v.clamp(RADIUS, 64.0 - RADIUS));
    if (u - cx).powi(2) + (v - cy).powi(2) > RADIUS * RADIUS {
        return [0, 0, 0, 0];
    }
    let even_row = (v / 5.33).floor().rem_euclid(2.0) < 1.0;
    let teeth = (24.0..40.0).contains(&u) && v < 32.0 && even_row == (u < 32.0);
    let pull = (22.5..41.5).contains(&u) && (32.0..55.0).contains(&v);
    let hole = (28.0..36.0).contains(&u) && (43.0..50.0).contains(&v);
    if teeth || (pull && !hole) { [0x13, 0x1D, 0x3B, 0xFF] } else { [0x53, 0xE9, 0xC8, 0xFF] }
}

/// The icon at `size` × `size` pixels, RGBA, with 4 × 4 samples per pixel.
pub fn rgba(size: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let scale = 64.0 / size.max(1) as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            // Colour sums weighted by alpha, then alpha.
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let u = (x as f32 + (sx as f32 + 0.5) / SAMPLES as f32) * scale;
                    let v = (y as f32 + (sy as f32 + 0.5) / SAMPLES as f32) * scale;
                    let [pr, pg, pb, pa] = sample(u, v);
                    let w = u32::from(pa);
                    r += u32::from(pr) * w;
                    g += u32::from(pg) * w;
                    b += u32::from(pb) * w;
                    a += w;
                }
            }
            let channel = |sum: u32| sum.checked_div(a).map_or(0, |c| u8::try_from(c).unwrap_or(u8::MAX));
            let alpha = u8::try_from(a / (SAMPLES * SAMPLES)).unwrap_or(u8::MAX);
            out.extend_from_slice(&[channel(r), channel(g), channel(b), alpha]);
        }
    }
    out
}
