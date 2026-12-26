// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only Microsoft Cabinet (CAB) back end, written from the published
//! [MS-CAB] specification (Microsoft Open Specifications: CFHEADER, CFFOLDER,
//! CFFILE, CFDATA and the data-block checksum).
//!
//! Stored and MSZIP folders are decoded here (MSZIP with flate2: each block
//! is a raw deflate stream that may refer back to the previous 32 KiB, so the
//! inflater is primed with them as a stored block); LZX folders with the
//! `lzxd` crate. Quantum folders and files continued from or into another
//! cabinet of a set are listed but refused when their data is needed.
//!
//! Data is streamed folder by folder; a file is never read by name, so
//! duplicate names cannot return another file's data. Every block is checked
//! (checksum when present, exact decoded size) and the bytes decoded in total,
//! including those skipped to reach a selected file, are bounded by the same
//! limits as extraction.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use flate2::{Decompress, FlushDecompress, Status};
use zipcraft_core::error::LimitKind;
use zipcraft_core::{EntryInfo, EntryKind, Error, Limits, Result};

use crate::stream::{Exact, corrupt, read_block, skip};
use crate::time_fmt::format_dos;
use crate::{ReadOptions, Visitor};

pub(crate) const MAGIC: &[u8] = b"MSCF";
const FLAG_PREV: u16 = 0x1;
const FLAG_NEXT: u16 = 0x2;
const FLAG_RESERVE: u16 = 0x4;
const ATTR_NAME_UTF8: u16 = 0x80;
/// Folder indexes that mark files continued across cabinets of a set.
const CONTINUED: u16 = 0xFFFD;
/// Largest name (including its terminator) and header reserve in the spec.
const MAX_NAME: usize = 256;
const MAX_HEADER_RESERVE: usize = 60_000;
/// MSZIP and LZX blocks decode to at most 32 KiB; stored blocks are allowed
/// the full 16-bit field.
const MAX_CHUNK: usize = 32 * 1024;
const DEFLATE_WINDOW: usize = 32 * 1024;

#[derive(Clone, Copy)]
enum Method {
    Stored,
    MsZip,
    Quantum,
    Lzx(lzxd::WindowSize),
    Unknown(u16),
}

impl Method {
    fn from_field(field: u16) -> Self {
        match field & 0x000F {
            0 => Self::Stored,
            1 => Self::MsZip,
            2 => Self::Quantum,
            3 => match (field >> 8) & 0x1F {
                15 => Self::Lzx(lzxd::WindowSize::KB32),
                16 => Self::Lzx(lzxd::WindowSize::KB64),
                17 => Self::Lzx(lzxd::WindowSize::KB128),
                18 => Self::Lzx(lzxd::WindowSize::KB256),
                19 => Self::Lzx(lzxd::WindowSize::KB512),
                20 => Self::Lzx(lzxd::WindowSize::MB1),
                21 => Self::Lzx(lzxd::WindowSize::MB2),
                _ => Self::Unknown(field),
            },
            _ => Self::Unknown(field),
        }
    }
}

struct Folder {
    first_block: u64,
    blocks: u16,
    method: Method,
}

struct FileRecord {
    size: u32,
    offset: u32,
    folder: u16,
    date: u16,
    time: u16,
    attributes: u16,
    name: Vec<u8>,
}

struct Cabinet {
    folders: Vec<Folder>,
    files: Vec<FileRecord>,
    data_reserve: usize,
}

fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).and_then(|s| <[u8; 2]>::try_from(s).ok()).map_or(0, u16::from_le_bytes)
}

fn le32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).and_then(|s| <[u8; 4]>::try_from(s).ok()).map_or(0, u32::from_le_bytes)
}

fn exact(reader: &mut impl Read, buf: &mut [u8], what: &str) -> Result<()> {
    if buf.is_empty() || read_block(reader, buf)? { Ok(()) } else { Err(corrupt(format!("cab: truncated {what}"))) }
}

/// A NUL-terminated string of at most [`MAX_NAME`] bytes.
fn c_string(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut b = [0u8; 1];
        exact(reader, &mut b, "name")?;
        if b[0] == 0 {
            return Ok(out);
        }
        if out.len() + 1 >= MAX_NAME {
            return Err(corrupt("cab: name too long"));
        }
        out.push(b[0]);
    }
}

fn parse(reader: &mut BufReader<File>, limits: &Limits) -> Result<Cabinet> {
    let mut h = [0u8; 36];
    exact(reader, &mut h, "header")?;
    if h.get(..4) != Some(MAGIC) {
        return Err(corrupt("cab: bad signature"));
    }
    let files_offset = u64::from(le32(&h, 16));
    let (minor, major) = (h[24], h[25]);
    if major != 1 || minor > 3 {
        return Err(Error::UnsupportedFormat(format!("CAB version {major}.{minor}")));
    }
    let folder_count = usize::from(le16(&h, 26));
    let file_count = usize::from(le16(&h, 28));
    let flags = le16(&h, 30);
    if file_count as u64 > limits.max_entries {
        return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: limits.max_entries });
    }
    let (mut folder_reserve, mut data_reserve) = (0usize, 0usize);
    if flags & FLAG_RESERVE != 0 {
        let mut r = [0u8; 4];
        exact(reader, &mut r, "reserve sizes")?;
        let header_reserve = usize::from(le16(&r, 0));
        if header_reserve > MAX_HEADER_RESERVE {
            return Err(corrupt("cab: header reserve too large"));
        }
        folder_reserve = usize::from(r[2]);
        data_reserve = usize::from(r[3]);
        skip(reader, header_reserve as u64)?;
    }
    // Names of the previous and next cabinets of a set: not needed here.
    for flag in [FLAG_PREV, FLAG_NEXT] {
        if flags & flag != 0 {
            c_string(reader)?;
            c_string(reader)?;
        }
    }
    let mut folders = Vec::with_capacity(folder_count);
    for _ in 0..folder_count {
        let mut f = [0u8; 8];
        exact(reader, &mut f, "folder")?;
        skip(reader, folder_reserve as u64)?;
        folders.push(Folder { first_block: u64::from(le32(&f, 0)), blocks: le16(&f, 4), method: Method::from_field(le16(&f, 6)) });
    }
    reader.seek(SeekFrom::Start(files_offset)).map_err(Error::read)?;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0..file_count {
        let mut f = [0u8; 16];
        exact(reader, &mut f, "file entry")?;
        let name = c_string(reader)?;
        files.push(FileRecord {
            size: le32(&f, 0),
            offset: le32(&f, 4),
            folder: le16(&f, 8),
            date: le16(&f, 10),
            time: le16(&f, 12),
            attributes: le16(&f, 14),
            name,
        });
    }
    Ok(Cabinet { folders, files, data_reserve })
}

fn entry_info(index: usize, file: &FileRecord) -> EntryInfo {
    // CAB names use '\' as the separator.
    // Names not flagged UTF-8 are in an OEM code page (most often 437), but
    // some writers store UTF-8 without the flag: valid UTF-8 is taken as such.
    let name = match std::str::from_utf8(&file.name) {
        Ok(text) => text.to_owned(),
        Err(_) if file.attributes & ATTR_NAME_UTF8 != 0 => String::from_utf8_lossy(&file.name).into_owned(),
        Err(_) => crate::legacy::cp437(&file.name),
    };
    let name = name.replace('\\', "/");
    EntryInfo {
        index,
        name,
        kind: EntryKind::File,
        size: u64::from(file.size),
        compressed_size: None,
        modified: format_dos(file.date, file.time),
        encrypted: false,
    }
}

/// The checksum of [MS-CAB] §2.4 (XOR of little-endian 32-bit words; the
/// last 1–3 bytes are combined most significant first).
fn checksum(data: &[u8], seed: u32) -> u32 {
    let mut sum = seed;
    let (words, rest) = data.as_chunks::<4>();
    for word in words {
        sum ^= u32::from_le_bytes(*word);
    }
    sum ^ rest.iter().fold(0u32, |acc, &b| (acc << 8) | u32::from(b))
}

enum Decoder {
    Stored,
    MsZip { inflate: Box<Decompress>, window: Vec<u8> },
    Lzx(Box<lzxd::Lzxd>),
}

impl Decoder {
    fn new(method: Method) -> Result<Self> {
        match method {
            Method::Stored => Ok(Self::Stored),
            Method::MsZip => Ok(Self::MsZip { inflate: Box::new(Decompress::new(false)), window: Vec::new() }),
            Method::Lzx(window) => Ok(Self::Lzx(Box::new(lzxd::Lzxd::new(window)))),
            Method::Quantum => Err(Error::UnsupportedFormat(String::from("CAB folder compressed with Quantum"))),
            Method::Unknown(field) => Err(Error::UnsupportedFormat(format!("CAB compression type {field:#06x}"))),
        }
    }

    fn decode(&mut self, data: Vec<u8>, size: usize) -> Result<Vec<u8>> {
        match self {
            Self::Stored if data.len() == size => Ok(data),
            Self::Stored => Err(corrupt("cab: stored block size mismatch")),
            Self::MsZip { inflate, window } => mszip(inflate, window, &data, size),
            Self::Lzx(lzx) => lzx.decompress_next(&data, size).map(<[u8]>::to_vec).map_err(|e| corrupt(format!("cab: LZX: {e}"))),
        }
    }
}

fn mszip(inflate: &mut Decompress, window: &mut Vec<u8>, data: &[u8], size: usize) -> Result<Vec<u8>> {
    let body = data.strip_prefix(b"CK").ok_or_else(|| corrupt("cab: MSZIP block without its signature"))?;
    let failed = |e: flate2::DecompressError| corrupt(format!("cab: MSZIP: {e}"));
    inflate.reset(false);
    if let Ok(len) = u16::try_from(window.len())
        && len > 0
    {
        // A non-final stored block holding the window makes it the history
        // the next stream may refer to.
        let mut prime = Vec::with_capacity(5 + window.len());
        prime.push(0);
        prime.extend_from_slice(&len.to_le_bytes());
        prime.extend_from_slice(&(!len).to_le_bytes());
        prime.extend_from_slice(window);
        let mut sink = vec![0u8; window.len()];
        inflate.decompress(&prime, &mut sink, FlushDecompress::Sync).map_err(failed)?;
        if inflate.total_out() != u64::from(len) {
            return Err(corrupt("cab: MSZIP history could not be restored"));
        }
    }
    let before = inflate.total_out();
    // One spare byte: a block that decodes to more than declared is caught.
    let mut out = vec![0u8; size + 1];
    let status = inflate.decompress(body, &mut out, FlushDecompress::Finish).map_err(failed)?;
    let produced = inflate.total_out() - before;
    if status != Status::StreamEnd || produced != size as u64 {
        return Err(corrupt("cab: MSZIP block does not decode to its declared size"));
    }
    out.truncate(size);
    window.extend_from_slice(&out);
    if window.len() > DEFLATE_WINDOW {
        window.drain(..window.len() - DEFLATE_WINDOW);
    }
    Ok(out)
}

/// The decoded data of one folder, read block by block.
struct FolderStream {
    folder: usize,
    next_block: u64,
    blocks_left: u16,
    data_reserve: usize,
    decoder: Decoder,
    stored: bool,
    buf: Vec<u8>,
    at: usize,
    /// Uncompressed offset in the folder of `buf[at]`.
    position: u64,
    /// Bytes decoded so far by this visit (all folders), against `cap`.
    decoded: u64,
    cap: (u64, LimitKind, u64),
}

impl FolderStream {
    fn new(folder: usize, f: &Folder, data_reserve: usize, decoded: u64, cap: (u64, LimitKind, u64)) -> Result<Self> {
        Ok(Self {
            folder,
            next_block: f.first_block,
            blocks_left: f.blocks,
            data_reserve,
            decoder: Decoder::new(f.method)?,
            stored: matches!(f.method, Method::Stored),
            buf: Vec::new(),
            at: 0,
            position: 0,
            decoded,
            cap,
        })
    }

    /// Loads the next block; `false` once the folder has no more.
    fn load(&mut self, reader: &mut BufReader<File>) -> Result<bool> {
        if self.blocks_left == 0 {
            return Ok(false);
        }
        reader.seek(SeekFrom::Start(self.next_block)).map_err(Error::read)?;
        let mut h = [0u8; 8];
        exact(reader, &mut h, "data block")?;
        let (sum, packed, size) = (le32(&h, 0), usize::from(le16(&h, 4)), usize::from(le16(&h, 6)));
        let mut reserve = vec![0u8; self.data_reserve];
        exact(reader, &mut reserve, "data block")?;
        let mut data = vec![0u8; packed];
        exact(reader, &mut data, "data block")?;
        self.next_block = self.next_block.saturating_add((8 + self.data_reserve + packed) as u64);
        self.blocks_left -= 1;
        if sum != 0 {
            let mut tail = h.get(4..8).unwrap_or(&[]).to_vec();
            tail.extend_from_slice(&reserve);
            if checksum(&tail, checksum(&data, 0)) != sum {
                return Err(corrupt("cab: data block checksum mismatch"));
            }
        }
        if size == 0 {
            return Err(Error::UnsupportedOperation { format: "cab", operation: "read data continued in another cabinet" });
        }
        if size > MAX_CHUNK && !self.stored {
            return Err(corrupt("cab: data block larger than 32 KiB"));
        }
        self.decoded = self.decoded.saturating_add(size as u64);
        let (limit, kind, reported) = self.cap;
        if self.decoded > limit {
            return Err(Error::LimitExceeded { kind, limit: reported });
        }
        self.buf = self.decoder.decode(data, size)?;
        self.at = 0;
        Ok(true)
    }

    fn read(&mut self, reader: &mut BufReader<File>, out: &mut [u8]) -> Result<usize> {
        while self.at >= self.buf.len() {
            if !self.load(reader)? {
                return Ok(0);
            }
        }
        let available = self.buf.get(self.at..).unwrap_or(&[]);
        let n = available.len().min(out.len());
        if let (Some(dst), Some(src)) = (out.get_mut(..n), available.get(..n)) {
            dst.copy_from_slice(src);
        }
        self.at += n;
        self.position += n as u64;
        Ok(n)
    }
}

/// [`FolderStream`] and its file as one `Read`.
struct Bound<'a> {
    stream: &'a mut FolderStream,
    reader: &'a mut BufReader<File>,
}

impl Read for Bound<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(self.reader, buf).map_err(|e| match e {
            Error::Corrupt(text) => io::Error::new(io::ErrorKind::InvalidData, text),
            // `Error::read` recovers limit and other typed errors.
            other => io::Error::other(other),
        })
    }
}

/// Decoding stops past this many bytes: what extraction itself would allow.
fn decode_cap(limits: &Limits, archive_len: u64) -> (u64, LimitKind, u64) {
    let by_ratio = archive_len.max(1).saturating_mul(limits.max_ratio).max(limits.ratio_grace_bytes);
    if by_ratio < limits.max_total_bytes {
        (by_ratio, LimitKind::Ratio, limits.max_ratio)
    } else {
        (limits.max_total_bytes, LimitKind::TotalBytes, limits.max_total_bytes)
    }
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let file = crate::open(path)?;
    let archive_len = file.metadata().map_err(|e| Error::io("inspect", path, e))?.len();
    let mut reader = BufReader::new(file);
    let cab = parse(&mut reader, &options.limits)?;
    let cap = decode_cap(&options.limits, archive_len);
    let mut stream: Option<FolderStream> = None;
    for (index, file) in cab.files.iter().enumerate() {
        let info = entry_info(index, file);
        if !visitor.wants(&info)? {
            continue;
        }
        if file.folder >= CONTINUED {
            return Err(Error::UnsupportedOperation { format: "cab", operation: "read a file continued in another cabinet" });
        }
        let folder_index = usize::from(file.folder);
        let folder = cab.folders.get(folder_index).ok_or_else(|| corrupt("cab: file refers to a missing folder"))?;
        let offset = u64::from(file.offset);
        // Files are normally stored in folder order; going back restarts the folder.
        let reusable = stream.as_ref().is_some_and(|s| s.folder == folder_index && s.position <= offset);
        if !reusable {
            let decoded = stream.as_ref().map_or(0, |s| s.decoded);
            stream = Some(FolderStream::new(folder_index, folder, cab.data_reserve, decoded, cap)?);
        }
        let Some(current) = stream.as_mut() else { continue };
        let mut bound = Bound { stream: current, reader: &mut reader };
        let gap = offset - bound.stream.position;
        Exact::new(&mut bound, gap).drain()?;
        let mut data = Exact::new(&mut bound, u64::from(file.size));
        visitor.visit(&info, &mut data)?;
        data.drain()?;
    }
    Ok(())
}
