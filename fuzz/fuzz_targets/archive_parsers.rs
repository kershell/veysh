#![no_main]
use libfuzzer_sys::fuzz_target;
use veysh::archive::{inflate_decompress, inspect_archive_bytes, ArchiveFormat};

fuzz_target!(|data: &[u8]| {
    // Cap decompression output tightly during fuzzing to avoid OOM in libFuzzer workers.
    let _ = inflate_decompress(data, 256 * 1024);
    let _ = inspect_archive_bytes(ArchiveFormat::Gzip, data);
    let _ = inspect_archive_bytes(ArchiveFormat::Tar, data);
    let _ = inspect_archive_bytes(ArchiveFormat::Zip, data);
});
