//! Pure-Rust, zero-dependency, `#![forbid(unsafe_code)]` archive engine.
//! Supports `.tar`, `.tar.gz` / `.tgz`, `.gz`, and `.zip` with real RFC 1951 DEFLATE
//! compression/decompression, zip-slip protection, non-overwrite guarantees, and
//! decompression-bomb limits.

use crate::error::{Result, VeyshError};
use crate::fs_ops::{has_windows_drive_prefix, write_atomic};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const MAX_EXTRACT_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 50_000;
const MAX_TAR_LONG_NAME: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Tar,
    TarGz,
    Gzip,
    Zip,
}

impl ArchiveFormat {
    pub fn detect(path: &Path) -> Result<Self> {
        let lower = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            Ok(Self::TarGz)
        } else if lower.ends_with(".tar") {
            Ok(Self::Tar)
        } else if lower.ends_with(".gz") {
            Ok(Self::Gzip)
        } else if lower.ends_with(".zip") {
            Ok(Self::Zip)
        } else {
            Err(VeyshError::archive(format!(
                "unsupported archive format for '{}'",
                path.display()
            ))
            .with_hint("supported extensions: .tar, .tar.gz, .tgz, .gz, .zip"))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntryInfo {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

// ---------------------------------------------------------------------------
// CRC32 (IEEE 802.3)
// ---------------------------------------------------------------------------

pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                if c & 1 != 0 {
                    c = 0xEDB8_8320 ^ (c >> 1);
                } else {
                    c >>= 1;
                }
            }
            *slot = c;
        }
        t
    });
    let mut crc = !0u32;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

// ---------------------------------------------------------------------------
// RFC 1951 DEFLATE (LZ77 + Fixed Huffman encoder, Stored/Fixed/Dynamic decoder)
// ---------------------------------------------------------------------------

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CODE_LEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitWriter {
    out: Vec<u8>,
    buf: u64,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            buf: 0,
            bits: 0,
        }
    }

    fn write_bits_lsb(&mut self, value: u32, count: u32) {
        self.buf |= u64::from(value) << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }

    fn write_bits_msb(&mut self, value: u32, count: u32) {
        let mut rev = 0u32;
        for i in 0..count {
            if (value >> (count - 1 - i)) & 1 != 0 {
                rev |= 1 << i;
            }
        }
        self.write_bits_lsb(rev, count);
    }

    fn align_byte(&mut self) {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf = 0;
            self.bits = 0;
        }
    }

    fn write_raw_bytes(&mut self, bytes: &[u8]) {
        self.align_byte();
        self.out.extend_from_slice(bytes);
    }

    fn finish(mut self) -> Vec<u8> {
        self.align_byte();
        self.out
    }
}

fn write_fixed_litlen(bw: &mut BitWriter, sym: u16) {
    match sym {
        0..=143 => bw.write_bits_msb(0x30 + u32::from(sym), 8),
        144..=255 => bw.write_bits_msb(0x190 + u32::from(sym - 144), 9),
        256..=279 => bw.write_bits_msb(u32::from(sym - 256), 7),
        280..=287 => bw.write_bits_msb(0xC0 + u32::from(sym - 280), 8),
        _ => unreachable!("invalid litlen symbol"),
    }
}

fn encode_length(len: usize) -> (u16, u32, u32) {
    debug_assert!((3..=258).contains(&len));
    if len == 258 {
        return (285, 0, 0);
    }
    let mut idx = 0;
    for i in (0..28).rev() {
        if usize::from(LEN_BASE[i]) <= len {
            idx = i;
            break;
        }
    }
    let extra_bits = u32::from(LEN_EXTRA[idx]);
    let extra_val = (len - usize::from(LEN_BASE[idx])) as u32;
    (257 + idx as u16, extra_val, extra_bits)
}

fn encode_dist(dist: usize) -> (u32, u32, u32) {
    debug_assert!((1..=32768).contains(&dist));
    let mut idx = 0;
    for i in (0..30).rev() {
        if usize::from(DIST_BASE[i]) <= dist {
            idx = i;
            break;
        }
    }
    let extra_bits = u32::from(DIST_EXTRA[idx]);
    let extra_val = (dist - usize::from(DIST_BASE[idx])) as u32;
    (idx as u32, extra_val, extra_bits)
}

fn deflate_stored(input: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new();
    if input.is_empty() {
        bw.write_bits_lsb(1, 1); // BFINAL
        bw.write_bits_lsb(0, 2); // BTYPE=00 (stored)
        bw.align_byte();
        bw.out.extend_from_slice(&0u16.to_le_bytes());
        bw.out.extend_from_slice(&(!0u16).to_le_bytes());
        return bw.finish();
    }
    let chunks: Vec<&[u8]> = input.chunks(65_535).collect();
    for (ci, chunk) in chunks.iter().enumerate() {
        let is_final = u32::from(ci + 1 == chunks.len());
        bw.write_bits_lsb(is_final, 1);
        bw.write_bits_lsb(0, 2);
        bw.align_byte();
        let len = chunk.len() as u16;
        bw.out.extend_from_slice(&len.to_le_bytes());
        bw.out.extend_from_slice(&(!len).to_le_bytes());
        bw.write_raw_bytes(chunk);
    }
    bw.finish()
}

/// Compresses bytes using RFC 1951 DEFLATE (LZ77 + fixed Huffman), falling back to
/// stored blocks when incompressible so output never inflates significantly.
pub fn deflate_compress(input: &[u8]) -> Vec<u8> {
    if input.len() < 16 {
        return deflate_stored(input);
    }
    const WINDOW: usize = 32_768;
    const HASH_BITS: usize = 14;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    const MAX_CHAIN: usize = 32;

    let hash3 = |pos: usize| -> usize {
        let v = (u32::from(input[pos]) << 16)
            ^ (u32::from(input[pos + 1]) << 8)
            ^ u32::from(input[pos + 2]);
        ((v.wrapping_mul(0x9E37_79B1)) >> (32 - HASH_BITS)) as usize
    };

    let mut head = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; input.len()];
    let mut bw = BitWriter::new();
    bw.write_bits_lsb(1, 1); // BFINAL = 1
    bw.write_bits_lsb(1, 2); // BTYPE = 01 (fixed Huffman)

    let mut pos = 0usize;
    while pos < input.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if pos + 3 <= input.len() {
            let h = hash3(pos);
            let mut cur = head[h];
            let mut depth = 0usize;
            let limit = pos.saturating_sub(WINDOW);
            while cur != usize::MAX && cur >= limit && depth < MAX_CHAIN {
                let max_len = (input.len() - pos).min(258);
                let mut l = 0usize;
                while l < max_len && input[cur + l] == input[pos + l] {
                    l += 1;
                }
                if l >= 3 && l > best_len {
                    best_len = l;
                    best_dist = pos - cur;
                    if l == 258 {
                        break;
                    }
                }
                cur = prev[cur];
                depth += 1;
            }
            prev[pos] = head[h];
            head[h] = pos;
        }

        if best_len >= 3 {
            let (lsym, lextra, lbits) = encode_length(best_len);
            write_fixed_litlen(&mut bw, lsym);
            if lbits > 0 {
                bw.write_bits_lsb(lextra, lbits);
            }
            let (dsym, dextra, dbits) = encode_dist(best_dist);
            bw.write_bits_msb(dsym, 5);
            if dbits > 0 {
                bw.write_bits_lsb(dextra, dbits);
            }
            for step in 1..best_len {
                if pos + step + 3 <= input.len() {
                    let h = hash3(pos + step);
                    prev[pos + step] = head[h];
                    head[h] = pos + step;
                }
            }
            pos += best_len;
        } else {
            write_fixed_litlen(&mut bw, u16::from(input[pos]));
            pos += 1;
        }
    }
    write_fixed_litlen(&mut bw, 256); // end-of-block
    let compressed = bw.finish();
    let stored = deflate_stored(input);
    if compressed.len() < stored.len() {
        compressed
    } else {
        stored
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn fill(&mut self, needed: u32) -> Result<()> {
        while self.bit_count < needed {
            if self.byte_pos >= self.data.len() {
                return Err(VeyshError::archive("unexpected end of compressed stream"));
            }
            self.bit_buf |= u64::from(self.data[self.byte_pos]) << self.bit_count;
            self.byte_pos += 1;
            self.bit_count += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, count: u32) -> Result<u32> {
        if count == 0 {
            return Ok(0);
        }
        self.fill(count)?;
        let val = (self.bit_buf & ((1u64 << count) - 1)) as u32;
        self.bit_buf >>= count;
        self.bit_count -= count;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let discard = self.bit_count % 8;
        self.bit_buf >>= discard;
        self.bit_count -= discard;
    }

    fn read_u16_aligned(&mut self) -> Result<u16> {
        if self.bit_count >= 16 {
            let val = (self.bit_buf & 0xFFFF) as u16;
            self.bit_buf >>= 16;
            self.bit_count -= 16;
            return Ok(val);
        }
        let b0 = self.read_byte_aligned()?;
        let b1 = self.read_byte_aligned()?;
        Ok(u16::from_le_bytes([b0, b1]))
    }

    fn read_byte_aligned(&mut self) -> Result<u8> {
        if self.bit_count >= 8 {
            let b = (self.bit_buf & 0xFF) as u8;
            self.bit_buf >>= 8;
            self.bit_count -= 8;
            Ok(b)
        } else if self.byte_pos < self.data.len() {
            let b = self.data[self.byte_pos];
            self.byte_pos += 1;
            Ok(b)
        } else {
            Err(VeyshError::archive(
                "unexpected end of stored DEFLATE block",
            ))
        }
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize >= 16 {
                return Err(VeyshError::archive("invalid Huffman code length"));
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut left = 1i32;
        for &c in &counts[1..] {
            left <<= 1;
            left -= i32::from(c);
            if left < 0 {
                return Err(VeyshError::archive("oversubscribed Huffman table"));
            }
        }
        let mut offsets = [0usize; 16];
        let mut sum = 0usize;
        for len in 1..16 {
            offsets[len] = sum;
            sum += usize::from(counts[len]);
        }
        let mut symbols = vec![0u16; sum];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                symbols[offsets[l as usize]] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..16 {
            code |= br.read_bits(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(VeyshError::archive("invalid Huffman symbol in stream"))
    }
}

fn fixed_tables() -> (Huffman, Huffman) {
    let mut lit_lengths = [0u8; 288];
    lit_lengths[0..=143].fill(8);
    lit_lengths[144..=255].fill(9);
    lit_lengths[256..=279].fill(7);
    lit_lengths[280..=287].fill(8);
    let dist_lengths = [5u8; 32];
    (
        Huffman::from_lengths(&lit_lengths).expect("valid fixed litlen"),
        Huffman::from_lengths(&dist_lengths).expect("valid fixed dist"),
    )
}

pub fn inflate_decompress(input: &[u8], max_out: u64) -> Result<Vec<u8>> {
    let mut br = BitReader::new(input);
    let mut out = Vec::new();
    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_u16_aligned()?;
                let nlen = br.read_u16_aligned()?;
                if len != !nlen {
                    return Err(VeyshError::archive("corrupted stored DEFLATE block header"));
                }
                if out.len() as u64 + u64::from(len) > max_out {
                    return Err(VeyshError::security(
                        "archive exceeds maximum permitted extracted size",
                    ));
                }
                for _ in 0..len {
                    out.push(br.read_byte_aligned()?);
                }
            }
            1 | 2 => {
                let (lit_tbl, dist_tbl) = if btype == 1 {
                    fixed_tables()
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    if hlit > 286 || hdist > 30 {
                        return Err(VeyshError::archive("invalid dynamic Huffman header"));
                    }
                    let mut cl_lengths = [0u8; 19];
                    for &slot in CODE_LEN_ORDER.iter().take(hclen) {
                        cl_lengths[slot] = br.read_bits(3)? as u8;
                    }
                    let cl_tbl = Huffman::from_lengths(&cl_lengths)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = cl_tbl.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last().ok_or_else(|| {
                                    VeyshError::archive("invalid Huffman repeat code 16")
                                })?;
                                let repeat = br.read_bits(2)? as usize + 3;
                                for _ in 0..repeat {
                                    lengths.push(prev);
                                }
                            }
                            17 => {
                                let repeat = br.read_bits(3)? as usize + 3;
                                lengths.resize(lengths.len() + repeat, 0);
                            }
                            18 => {
                                let repeat = br.read_bits(7)? as usize + 11;
                                lengths.resize(lengths.len() + repeat, 0);
                            }
                            _ => return Err(VeyshError::archive("invalid code-length symbol")),
                        }
                        if lengths.len() > total {
                            return Err(VeyshError::archive("Huffman code lengths exceed header"));
                        }
                    }
                    (
                        Huffman::from_lengths(&lengths[..hlit])?,
                        Huffman::from_lengths(&lengths[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_tbl.decode(&mut br)?;
                    match sym {
                        0..=255 => {
                            if out.len() as u64 >= max_out {
                                return Err(VeyshError::security(
                                    "archive exceeds maximum permitted extracted size",
                                ));
                            }
                            out.push(sym as u8);
                        }
                        256 => break,
                        257..=285 => {
                            let idx = (sym - 257) as usize;
                            let length = usize::from(LEN_BASE[idx])
                                + br.read_bits(u32::from(LEN_EXTRA[idx]))? as usize;
                            let dsym = dist_tbl.decode(&mut br)? as usize;
                            if dsym >= 30 {
                                return Err(VeyshError::archive("invalid distance symbol"));
                            }
                            let dist = usize::from(DIST_BASE[dsym])
                                + br.read_bits(u32::from(DIST_EXTRA[dsym]))? as usize;
                            if dist == 0 || dist > out.len() {
                                return Err(VeyshError::archive(
                                    "invalid back-reference distance in DEFLATE stream",
                                ));
                            }
                            if out.len() as u64 + length as u64 > max_out {
                                return Err(VeyshError::security(
                                    "archive exceeds maximum permitted extracted size",
                                ));
                            }
                            for _ in 0..length {
                                let b = out[out.len() - dist];
                                out.push(b);
                            }
                        }
                        _ => return Err(VeyshError::archive("invalid literal/length symbol")),
                    }
                }
            }
            _ => return Err(VeyshError::archive("reserved DEFLATE block type 3")),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// GZIP (RFC 1952)
// ---------------------------------------------------------------------------

pub fn gzip_compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 18);
    out.extend_from_slice(&[0x1F, 0x8B, 0x08, 0x00]); // magic, deflate, flags=0
    out.extend_from_slice(&0u32.to_le_bytes()); // mtime=0 for determinism
    out.extend_from_slice(&[0x00, 0xFF]); // XFL=0, OS=unknown
    out.extend_from_slice(&deflate_compress(data));
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

pub fn gzip_decompress(data: &[u8], max_out: u64) -> Result<Vec<u8>> {
    if data.len() < 18 || data[0] != 0x1F || data[1] != 0x8B {
        return Err(VeyshError::archive("invalid gzip header"));
    }
    if data[2] != 8 {
        return Err(VeyshError::archive("unsupported gzip compression method"));
    }
    let flags = data[3];
    let mut pos = 10usize;
    if flags & 0x04 != 0 {
        let len_end = pos
            .checked_add(2)
            .ok_or_else(|| VeyshError::archive("gzip header offset overflow"))?;
        if len_end > data.len() {
            return Err(VeyshError::archive("truncated gzip extra field"));
        }
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos = len_end
            .checked_add(xlen)
            .ok_or_else(|| VeyshError::archive("gzip extra field overflow"))?;
        if pos > data.len() {
            return Err(VeyshError::archive("truncated gzip extra field payload"));
        }
    }
    if flags & 0x08 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos = pos
            .checked_add(1)
            .ok_or_else(|| VeyshError::archive("gzip filename offset overflow"))?;
    }
    if flags & 0x10 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos = pos
            .checked_add(1)
            .ok_or_else(|| VeyshError::archive("gzip comment offset overflow"))?;
    }
    if flags & 0x02 != 0 {
        pos = pos
            .checked_add(2)
            .ok_or_else(|| VeyshError::archive("gzip CRC header offset overflow"))?;
    }
    let min_end = pos
        .checked_add(8)
        .ok_or_else(|| VeyshError::archive("gzip stream offset overflow"))?;
    if min_end > data.len() {
        return Err(VeyshError::archive("truncated gzip stream"));
    }
    let trailer_pos = data.len() - 8;
    let payload = &data[pos..trailer_pos];
    let out = inflate_decompress(payload, max_out)?;
    let expected_crc = u32::from_le_bytes([
        data[trailer_pos],
        data[trailer_pos + 1],
        data[trailer_pos + 2],
        data[trailer_pos + 3],
    ]);
    let expected_size = u32::from_le_bytes([
        data[trailer_pos + 4],
        data[trailer_pos + 5],
        data[trailer_pos + 6],
        data[trailer_pos + 7],
    ]);
    if crc32(&out) != expected_crc {
        return Err(VeyshError::archive("gzip CRC32 checksum mismatch"));
    }
    if (out.len() as u32) != expected_size {
        return Err(VeyshError::archive("gzip uncompressed size mismatch"));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Path Safety Validation (Zip-Slip & Traversal Prevention)
// ---------------------------------------------------------------------------

fn validate_entry_path(raw: &str) -> Result<PathBuf> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(VeyshError::security(
            "archive contains an empty or NUL path",
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || has_windows_drive_prefix(raw) {
        return Err(VeyshError::security(format!(
            "archive entry uses forbidden absolute path: '{raw}'"
        )));
    }
    let normalized = raw.replace('\\', "/");
    let mut clean = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(VeyshError::security(format!(
                "archive entry escapes destination directory via '..': '{raw}'"
            )));
        }
        clean.push(seg);
    }
    for comp in clean.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(VeyshError::security(format!(
                "archive entry contains unsafe path component: '{raw}'"
            )));
        }
    }
    Ok(clean)
}

fn collect_source_entries(source: &Path) -> Result<Vec<(String, PathBuf, bool)>> {
    let meta = fs::symlink_metadata(source)?;
    if meta.file_type().is_symlink() {
        return Err(VeyshError::security("refusing to archive symlink"));
    }
    let root_name = source
        .file_name()
        .ok_or_else(|| VeyshError::archive("source path has no name"))?
        .to_string_lossy()
        .into_owned();
    if meta.is_file() {
        return Ok(vec![(root_name, source.to_path_buf(), false)]);
    }
    if !meta.is_dir() {
        return Err(VeyshError::archive(
            "source must be a regular file or directory",
        ));
    }

    let mut out = Vec::new();
    let mut stack = vec![(root_name, source.to_path_buf())];
    while let Some((rel, abs)) = stack.pop() {
        out.push((format!("{rel}/"), abs.clone(), true));
        let mut children = fs::read_dir(&abs)?.collect::<std::io::Result<Vec<_>>>()?;
        children.sort_by_key(|e| e.file_name());
        let mut nested = Vec::new();
        for child in children {
            let kind = child.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            let name = child.file_name().to_string_lossy().into_owned();
            let child_rel = format!("{rel}/{name}");
            if kind.is_dir() {
                nested.push((child_rel, child.path()));
            } else if kind.is_file() {
                out.push((child_rel, child.path(), false));
            }
        }
        for pair in nested.into_iter().rev() {
            stack.push(pair);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// TAR (POSIX ustar + GNU LongLink for >100 byte UTF-8 paths)
// ---------------------------------------------------------------------------

fn write_tar_header(buf: &mut Vec<u8>, name: &str, size: u64, typeflag: u8) -> Result<()> {
    let name_bytes = name.as_bytes();
    if name_bytes.len() > 100 {
        // Emit GNU ././@LongLink entry first so long UTF-8 paths round-trip cleanly.
        let mut long_name = name_bytes.to_vec();
        long_name.push(0);
        write_tar_header(buf, "././@LongLink", long_name.len() as u64, b'L')?;
        buf.extend_from_slice(&long_name);
        let pad = (512 - (long_name.len() % 512)) % 512;
        buf.resize(buf.len() + pad, 0);
    }

    let mut hdr = [0u8; 512];
    let short_len = name_bytes.len().min(100);
    hdr[..short_len].copy_from_slice(&name_bytes[..short_len]);

    let mode = if typeflag == b'5' {
        b"0000755\0"
    } else {
        b"0000644\0"
    };
    hdr[100..108].copy_from_slice(mode);
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    let size_oct = format!("{size:011o}\0");
    hdr[124..136].copy_from_slice(size_oct.as_bytes());
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = typeflag;
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");

    let chksum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    let chk_oct = format!("{chksum:06o}\0 ");
    hdr[148..156].copy_from_slice(chk_oct.as_bytes());
    buf.extend_from_slice(&hdr);
    Ok(())
}

fn build_tar(source: &Path) -> Result<(Vec<u8>, Vec<ArchiveEntryInfo>)> {
    let entries = collect_source_entries(source)?;
    let mut tar = Vec::new();
    let mut info = Vec::new();
    for (rel, path, is_dir) in entries {
        if is_dir {
            write_tar_header(&mut tar, &rel, 0, b'5')?;
            info.push(ArchiveEntryInfo {
                name: rel,
                size: 0,
                is_dir: true,
            });
        } else {
            let bytes = fs::read(&path)?;
            write_tar_header(&mut tar, &rel, bytes.len() as u64, b'0')?;
            tar.extend_from_slice(&bytes);
            let pad = (512 - (bytes.len() % 512)) % 512;
            tar.resize(tar.len() + pad, 0);
            info.push(ArchiveEntryInfo {
                name: rel,
                size: bytes.len() as u64,
                is_dir: false,
            });
        }
    }
    tar.resize(tar.len() + 1024, 0); // two EOF blocks
    Ok((tar, info))
}

fn parse_octal(field: &[u8]) -> Result<u64> {
    let s = std::str::from_utf8(field)
        .map_err(|_| VeyshError::archive("invalid octal field in tar header"))?
        .trim_matches(|c: char| c == '\0' || c == ' ');
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8)
        .map_err(|_| VeyshError::archive(format!("invalid octal number '{s}' in tar header")))
}

fn cstr_utf8(bytes: &[u8]) -> Result<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8(bytes[..end].to_vec())
        .map_err(|_| VeyshError::archive("tar entry name is not valid UTF-8"))
}

fn parse_tar(bytes: &[u8]) -> Result<Vec<(ArchiveEntryInfo, Vec<u8>)>> {
    let mut pos = 0usize;
    let mut entries = Vec::new();
    let mut long_name: Option<String> = None;
    let mut total_size = 0u64;

    while pos + 512 <= bytes.len() {
        let hdr = &bytes[pos..pos + 512];
        pos += 512;
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let stored_chk = parse_octal(&hdr[148..156])?;
        let calc_chk: u64 = hdr[..148].iter().map(|&b| u64::from(b)).sum::<u64>()
            + 8 * 32u64
            + hdr[156..].iter().map(|&b| u64::from(b)).sum::<u64>();
        if stored_chk != calc_chk {
            return Err(VeyshError::archive("tar header checksum mismatch"));
        }
        let size = parse_octal(&hdr[124..136])?;
        let typeflag = hdr[156];
        let mut name = if let Some(ln) = long_name.take() {
            ln
        } else {
            let base = cstr_utf8(&hdr[..100])?;
            let prefix = cstr_utf8(&hdr[345..500])?;
            if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            }
        };

        let size_usize = usize::try_from(size)
            .map_err(|_| VeyshError::archive("tar entry size exceeds addressable memory"))?;
        let padded = size
            .checked_add(511)
            .map(|v| (v / 512) * 512)
            .ok_or_else(|| VeyshError::archive("tar entry size overflow"))?;
        let padded_usize = usize::try_from(padded)
            .map_err(|_| VeyshError::archive("tar padded size exceeds addressable memory"))?;
        let payload_end = pos
            .checked_add(size_usize)
            .ok_or_else(|| VeyshError::archive("tar payload offset overflow"))?;
        let next_pos = pos
            .checked_add(padded_usize)
            .ok_or_else(|| VeyshError::archive("tar next header offset overflow"))?;
        if payload_end > bytes.len() || next_pos > bytes.len() {
            return Err(VeyshError::archive("truncated tar entry payload"));
        }
        let payload = &bytes[pos..payload_end];
        pos = next_pos;

        if typeflag == b'L' {
            if payload.len() > MAX_TAR_LONG_NAME {
                return Err(VeyshError::security(
                    "tar long filename entry exceeds permitted limit",
                ));
            }
            long_name = Some(cstr_utf8(payload)?);
            continue;
        }
        if matches!(typeflag, b'x' | b'g') {
            // Skip PAX extended metadata headers safely.
            continue;
        }
        if matches!(typeflag, b'1' | b'2') {
            return Err(VeyshError::security(format!(
                "refusing to extract link entry from tar archive: '{name}'"
            )));
        }
        if !matches!(typeflag, b'0' | b'\0' | b'5') {
            return Err(VeyshError::security(format!(
                "unsupported tar entry type '{typeflag}' for '{name}'"
            )));
        }
        if entries.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(VeyshError::security(
                "archive exceeds maximum permitted entry count",
            ));
        }
        total_size = total_size.saturating_add(size);
        if total_size > MAX_EXTRACT_BYTES {
            return Err(VeyshError::security(
                "archive exceeds maximum permitted extracted size",
            ));
        }
        let is_dir = typeflag == b'5' || name.ends_with('/');
        if is_dir && !name.ends_with('/') {
            name.push('/');
        }
        let _ = validate_entry_path(&name)?;
        entries.push((ArchiveEntryInfo { name, size, is_dir }, payload.to_vec()));
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// ZIP (PKZIP with STORE & DEFLATE, UTF-8 names, Central Directory)
// ---------------------------------------------------------------------------

fn build_zip(source: &Path) -> Result<(Vec<u8>, Vec<ArchiveEntryInfo>)> {
    let entries = collect_source_entries(source)?;
    if entries.len() > u16::MAX as usize || entries.len() > MAX_ARCHIVE_ENTRIES {
        return Err(VeyshError::security(
            "archive exceeds maximum supported ZIP entry count",
        ));
    }
    let mut out = Vec::new();
    let mut cd = Vec::new();
    let mut info = Vec::new();

    for (rel, path, is_dir) in entries {
        let name_bytes = rel.as_bytes();
        if name_bytes.len() > u16::MAX as usize {
            return Err(VeyshError::archive(
                "zip entry filename exceeds 65535 bytes",
            ));
        }
        let raw = if is_dir { Vec::new() } else { fs::read(&path)? };
        if raw.len() > u32::MAX as usize || out.len() > u32::MAX as usize {
            return Err(VeyshError::archive("file exceeds 4 GiB ZIP32 format limit"));
        }
        let crc = crc32(&raw);
        let uncomp_size = raw.len() as u32;
        let (method, payload): (u16, Vec<u8>) = if is_dir || raw.len() < 32 {
            (0, raw)
        } else {
            let deflated = deflate_compress(&raw);
            if deflated.len() < raw.len() {
                (8, deflated)
            } else {
                (0, raw)
            }
        };
        let comp_size = payload.len() as u32;
        let local_offset = out.len() as u32;
        let flags: u16 = 0x0800; // UTF-8 filename

        // Local file header
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date (2022-01-01)
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);

        // Central directory header
        let ext_attr: u32 = if is_dir {
            (0o040755u32 << 16) | 0x10
        } else {
            0o100644u32 << 16
        };
        cd.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        cd.extend_from_slice(&0x0314u16.to_le_bytes()); // version made by: Unix, 2.0
        cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&flags.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0x5421u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&comp_size.to_le_bytes());
        cd.extend_from_slice(&uncomp_size.to_le_bytes());
        cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // extra len
        cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
        cd.extend_from_slice(&0u16.to_le_bytes()); // disk number
        cd.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        cd.extend_from_slice(&ext_attr.to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);

        info.push(ArchiveEntryInfo {
            name: rel,
            size: u64::from(uncomp_size),
            is_dir,
        });
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);
    let count = info.len() as u16;
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    Ok((out, info))
}

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16> {
    let end = off
        .checked_add(2)
        .ok_or_else(|| VeyshError::archive("zip header offset overflow"))?;
    let slice = bytes
        .get(off..end)
        .ok_or_else(|| VeyshError::archive("truncated zip header"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32> {
    let end = off
        .checked_add(4)
        .ok_or_else(|| VeyshError::archive("zip header offset overflow"))?;
    let slice = bytes
        .get(off..end)
        .ok_or_else(|| VeyshError::archive("truncated zip header"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_zip(bytes: &[u8], decode_payload: bool) -> Result<Vec<(ArchiveEntryInfo, Vec<u8>)>> {
    if bytes.len() < 22 {
        return Err(VeyshError::archive("invalid zip archive (too short)"));
    }
    let search_start = bytes.len().saturating_sub(65_535 + 22);
    let eocd_pos = (search_start..=bytes.len() - 22)
        .rev()
        .find(|&i| bytes[i..i + 4] == 0x0605_4B50u32.to_le_bytes())
        .ok_or_else(|| VeyshError::archive("zip end-of-central-directory record not found"))?;

    let total_entries = usize::from(read_u16_le(bytes, eocd_pos + 10)?);
    if total_entries > MAX_ARCHIVE_ENTRIES {
        return Err(VeyshError::security(
            "zip archive exceeds maximum permitted entry count",
        ));
    }
    let cd_size = read_u32_le(bytes, eocd_pos + 12)? as usize;
    let cd_offset = read_u32_le(bytes, eocd_pos + 16)? as usize;
    if cd_offset.saturating_add(cd_size) > bytes.len() {
        return Err(VeyshError::archive(
            "corrupted zip central directory offset",
        ));
    }

    let mut pos = cd_offset;
    let initial_cap = total_entries.min(cd_size / 46).min(1024);
    let mut entries = Vec::with_capacity(initial_cap);
    let mut total_uncomp = 0u64;

    for _ in 0..total_entries {
        if read_u32_le(bytes, pos)? != 0x0201_4B50 {
            return Err(VeyshError::archive("invalid zip central directory entry"));
        }
        let version_made_by = read_u16_le(bytes, pos + 4)?;
        let flags = read_u16_le(bytes, pos + 8)?;
        if flags & 0x01 != 0 {
            return Err(VeyshError::archive(
                "encrypted zip entries are not supported",
            ));
        }
        let method = read_u16_le(bytes, pos + 10)?;
        let expected_crc = read_u32_le(bytes, pos + 16)?;
        let comp_size = read_u32_le(bytes, pos + 20)? as usize;
        let uncomp_size = u64::from(read_u32_le(bytes, pos + 24)?);
        let name_len = usize::from(read_u16_le(bytes, pos + 28)?);
        let extra_len = usize::from(read_u16_le(bytes, pos + 30)?);
        let comment_len = usize::from(read_u16_le(bytes, pos + 32)?);
        let ext_attr = read_u32_le(bytes, pos + 38)?;
        let local_off = read_u32_le(bytes, pos + 42)? as usize;

        let name_start = pos
            .checked_add(46)
            .ok_or_else(|| VeyshError::archive("zip entry offset overflow"))?;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| VeyshError::archive("zip entry name offset overflow"))?;
        let name_bytes = bytes
            .get(name_start..name_end)
            .ok_or_else(|| VeyshError::archive("truncated zip entry filename"))?;
        let name = String::from_utf8(name_bytes.to_vec())
            .map_err(|_| VeyshError::archive("zip entry filename is not valid UTF-8"))?;
        pos = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| VeyshError::archive("zip central directory offset overflow"))?;

        // Check Unix symlink bit in creator OS = Unix (3).
        if (version_made_by >> 8) == 3 && ((ext_attr >> 16) & 0o170000) == 0o120000 {
            return Err(VeyshError::security(format!(
                "refusing to extract symlink entry from zip: '{name}'"
            )));
        }
        let _ = validate_entry_path(&name)?;
        let is_dir = name.ends_with('/');
        total_uncomp = total_uncomp.saturating_add(uncomp_size);
        if total_uncomp > MAX_EXTRACT_BYTES {
            return Err(VeyshError::security(
                "zip archive exceeds maximum permitted extracted size",
            ));
        }

        let payload = if decode_payload && !is_dir {
            if read_u32_le(bytes, local_off)? != 0x0403_4B50 {
                return Err(VeyshError::archive("invalid zip local file header"));
            }
            let l_name_len = usize::from(read_u16_le(
                bytes,
                local_off
                    .checked_add(26)
                    .ok_or_else(|| VeyshError::archive("zip local header overflow"))?,
            )?);
            let l_extra_len = usize::from(read_u16_le(
                bytes,
                local_off
                    .checked_add(28)
                    .ok_or_else(|| VeyshError::archive("zip local header overflow"))?,
            )?);
            let data_start = local_off
                .checked_add(30)
                .and_then(|v| v.checked_add(l_name_len))
                .and_then(|v| v.checked_add(l_extra_len))
                .ok_or_else(|| VeyshError::archive("zip entry data offset overflow"))?;
            let data_end = data_start
                .checked_add(comp_size)
                .ok_or_else(|| VeyshError::archive("zip entry size overflow"))?;
            let comp_data = bytes
                .get(data_start..data_end)
                .ok_or_else(|| VeyshError::archive("truncated zip entry data"))?;
            let decoded = match method {
                0 => {
                    if comp_data.len() as u64 > MAX_EXTRACT_BYTES {
                        return Err(VeyshError::security(
                            "zip entry exceeds maximum extraction size",
                        ));
                    }
                    comp_data.to_vec()
                }
                8 => inflate_decompress(comp_data, MAX_EXTRACT_BYTES)?,
                other => {
                    return Err(VeyshError::archive(format!(
                        "unsupported zip compression method {other} for '{name}'"
                    )));
                }
            };
            if decoded.len() as u64 != uncomp_size {
                return Err(VeyshError::archive(format!(
                    "zip entry size mismatch for '{name}'"
                )));
            }
            if crc32(&decoded) != expected_crc {
                return Err(VeyshError::archive(format!(
                    "zip CRC32 mismatch for '{name}'"
                )));
            }
            decoded
        } else {
            Vec::new()
        };

        entries.push((
            ArchiveEntryInfo {
                name,
                size: uncomp_size,
                is_dir,
            },
            payload,
        ));
    }

    Ok(entries)
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Parses archive metadata and payloads in memory (also used by fuzz targets).
pub fn inspect_archive_bytes(fmt: ArchiveFormat, raw: &[u8]) -> Result<Vec<ArchiveEntryInfo>> {
    match fmt {
        ArchiveFormat::Tar => Ok(parse_tar(raw)?.into_iter().map(|(i, _)| i).collect()),
        ArchiveFormat::TarGz => {
            let tar = gzip_decompress(raw, MAX_EXTRACT_BYTES)?;
            Ok(parse_tar(&tar)?.into_iter().map(|(i, _)| i).collect())
        }
        ArchiveFormat::Zip => Ok(parse_zip(raw, true)?.into_iter().map(|(i, _)| i).collect()),
        ArchiveFormat::Gzip => {
            let decoded = gzip_decompress(raw, MAX_EXTRACT_BYTES)?;
            Ok(vec![ArchiveEntryInfo {
                name: "stream".into(),
                size: decoded.len() as u64,
                is_dir: false,
            }])
        }
    }
}

pub fn compress(source: &Path, archive: &Path, preview: bool) -> Result<Vec<ArchiveEntryInfo>> {
    if fs::symlink_metadata(archive).is_ok() {
        return Err(VeyshError::security(format!(
            "refusing to overwrite existing archive: {}",
            archive.display()
        )));
    }
    let fmt = ArchiveFormat::detect(archive)?;
    if fmt == ArchiveFormat::Gzip && !fs::symlink_metadata(source)?.is_file() {
        return Err(VeyshError::archive(
            "single-file .gz format requires a regular file; use .tar.gz or .zip for directories",
        ));
    }
    if preview {
        if fmt == ArchiveFormat::Gzip {
            let meta = fs::symlink_metadata(source)?;
            return Ok(vec![ArchiveEntryInfo {
                name: source
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                size: meta.len(),
                is_dir: false,
            }]);
        }
        return Ok(collect_source_entries(source)?
            .into_iter()
            .map(|(name, path, is_dir)| ArchiveEntryInfo {
                name,
                size: if is_dir {
                    0
                } else {
                    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
                },
                is_dir,
            })
            .collect());
    }

    let (bytes, info) = match fmt {
        ArchiveFormat::Tar => build_tar(source)?,
        ArchiveFormat::TarGz => {
            let (tar, info) = build_tar(source)?;
            (gzip_compress(&tar), info)
        }
        ArchiveFormat::Gzip => {
            let raw = fs::read(source)?;
            let name = source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (
                gzip_compress(&raw),
                vec![ArchiveEntryInfo {
                    name,
                    size: raw.len() as u64,
                    is_dir: false,
                }],
            )
        }
        ArchiveFormat::Zip => build_zip(source)?,
    };

    write_atomic(archive, &bytes, false)?;
    Ok(info)
}

pub fn extract(archive: &Path, dest: &Path, preview: bool) -> Result<Vec<ArchiveEntryInfo>> {
    let fmt = ArchiveFormat::detect(archive)?;
    let raw = fs::read(archive)?;
    if fmt == ArchiveFormat::Gzip {
        let decoded = gzip_decompress(&raw, MAX_EXTRACT_BYTES)?;
        let out_name = archive
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "extracted.bin".into());
        let safe_rel = validate_entry_path(&out_name)?;
        let info = vec![ArchiveEntryInfo {
            name: safe_rel.to_string_lossy().into_owned(),
            size: decoded.len() as u64,
            is_dir: false,
        }];
        if !preview {
            fs::create_dir_all(dest)?;
            let target = dest.join(safe_rel);
            write_atomic(&target, &decoded, false)?;
        }
        return Ok(info);
    }

    let entries = match fmt {
        ArchiveFormat::Tar => parse_tar(&raw)?,
        ArchiveFormat::TarGz => {
            let tar = gzip_decompress(&raw, MAX_EXTRACT_BYTES)?;
            parse_tar(&tar)?
        }
        ArchiveFormat::Zip => parse_zip(&raw, !preview)?,
        ArchiveFormat::Gzip => unreachable!(),
    };

    let infos: Vec<ArchiveEntryInfo> = entries.iter().map(|(i, _)| i.clone()).collect();
    if preview {
        return Ok(infos);
    }

    // Validate every target doesn't exist before writing any files (non-overwrite guarantee).
    fs::create_dir_all(dest)?;
    for (entry, _) in &entries {
        if entry.is_dir {
            continue;
        }
        let rel = validate_entry_path(&entry.name)?;
        let target = dest.join(&rel);
        if fs::symlink_metadata(&target).is_ok() {
            return Err(VeyshError::security(format!(
                "refusing to overwrite existing file during extract: {}",
                target.display()
            )));
        }
    }

    for (entry, payload) in entries {
        let rel = validate_entry_path(&entry.name)?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dest.join(&rel);
        if entry.is_dir {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut f = File::options().write(true).create_new(true).open(&target)?;
            f.write_all(&payload)?;
            f.sync_all()?;
        }
    }
    Ok(infos)
}
