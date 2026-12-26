// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decoding of names stored in legacy single-byte code pages.

/// Code page 437 (the original IBM PC / MS-DOS OEM set), bytes 0x80–0xFF,
/// sixteen per row, from the code page's published table.
const CP437_HIGH: [&str; 8] = [
    "ÇüéâäàåçêëèïîìÄÅ",
    "ÉæÆôöòûùÿÖÜ¢£¥₧ƒ",
    "áíóúñÑªº¿⌐¬½¼¡«»",
    "░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
    "└┴┬├─┼╞╟╚╔╩╦╠═╬╧",
    "╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀",
    "αßΓπΣσµτΦΘΩδ∞φε∩",
    "≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}",
];

/// Decodes `bytes` as code page 437. ASCII bytes map to themselves; control
/// characters are kept as they are (the path sanitiser refuses them).
pub(crate) fn cp437(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                char::from(b)
            } else {
                let i = usize::from(b - 0x80);
                CP437_HIGH.get(i / 16).and_then(|row| row.chars().nth(i % 16)).unwrap_or(char::REPLACEMENT_CHARACTER)
            }
        })
        .collect()
}
