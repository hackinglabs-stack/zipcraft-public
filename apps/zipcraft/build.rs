// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! For Windows targets only: writes the icon of `src/icon.rs` as an `.ico`
//! file in `OUT_DIR` and embeds it, with version information naming Hacking
//! Labs APS, into `zipcraft.exe`. Nothing is generated for other targets.

use std::io;
use std::path::PathBuf;

#[path = "src/icon.rs"]
mod icon;

/// An `.ico` holding one 32-bit image (BITMAPINFOHEADER, bottom-up BGRA,
/// empty AND mask) per size.
fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let rgba = icon::rgba(size);
            let mask_row = size.div_ceil(32) * 4;
            let mut bmp = Vec::new();
            for field in [40u32, size, size * 2] {
                bmp.extend_from_slice(&field.to_le_bytes());
            }
            bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
            bmp.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
            for field in [0u32, size * size * 4 + mask_row * size, 0, 0, 0, 0] {
                bmp.extend_from_slice(&field.to_le_bytes());
            }
            for y in (0..size).rev() {
                let start = (y * size * 4) as usize;
                for px in rgba.get(start..start + (size * 4) as usize).unwrap_or(&[]).chunks(4) {
                    if let [r, g, b, a] = *px {
                        bmp.extend_from_slice(&[b, g, r, a]);
                    }
                }
            }
            bmp.resize(bmp.len() + (mask_row * size) as usize, 0);
            bmp
        })
        .collect();
    let count = u16::try_from(sizes.len()).unwrap_or(0);
    let mut out = Vec::new();
    for field in [0u16, 1, count] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    let mut offset = 6 + 16 * sizes.len();
    for (&size, image) in sizes.iter().zip(&images) {
        let side = u8::try_from(size).unwrap_or(0); // 0 means 256
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&u32::try_from(image.len()).unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&u32::try_from(offset).unwrap_or(0).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("OUT_DIR is not set"))?);
    let path = out_dir.join("zipcraft.ico");
    std::fs::write(&path, ico(&[16, 20, 24, 32, 40, 48, 64, 256]))?;
    let icon_path = path.to_str().ok_or_else(|| io::Error::other("OUT_DIR is not valid UTF-8"))?;
    winresource::WindowsResource::new()
        .set_icon(icon_path)
        .set("ProductName", "ZipCraft")
        .set("FileDescription", "ZipCraft archive manager")
        .set("CompanyName", "Hacking Labs APS")
        .set("LegalCopyright", "© 2026 Hacking Labs APS")
        .set("Comments", "Developed by Hacking Labs APS")
        .set("InternalName", "zipcraft")
        .set("OriginalFilename", "zipcraft.exe")
        .compile()
}
