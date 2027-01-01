use veysh::{
    archive::{inflate_decompress, inspect_archive_bytes, ArchiveFormat},
    block_depth,
    highlight::highlight_line,
    net::validate_url,
    parse_program, tokenize,
    toml_lite::parse_toml,
    words,
    workspace::{extract_version, Manifest, VersionReq},
};

#[test]
fn parser_rejects_deep_nesting_without_stack_overflow() {
    let parens = format!("print {}1{}", "(".repeat(120), ")".repeat(120));
    assert!(parse_program(&parens)
        .unwrap_err()
        .to_string()
        .contains("nesting depth"));

    let brackets = format!("set x to {}1{}", "[".repeat(120), "]".repeat(120));
    assert!(parse_program(&brackets)
        .unwrap_err()
        .to_string()
        .contains("nesting depth"));

    let nots = format!("if {}true\nsay ok\nend\n", "not ".repeat(120));
    assert!(parse_program(&nots)
        .unwrap_err()
        .to_string()
        .contains("nesting depth"));

    let negs = format!("print {}1", "- ".repeat(120));
    assert!(parse_program(&negs)
        .unwrap_err()
        .to_string()
        .contains("nesting depth"));

    let ifs = format!("{}{}", "if true\n".repeat(120), "end\n".repeat(120));
    assert!(parse_program(&ifs)
        .unwrap_err()
        .to_string()
        .contains("nesting depth"));
}

#[test]
fn archive_parsers_reject_malformed_headers_and_oversized_long_names() {
    // Gzip header with FEXTRA xlen exceeding buffer.
    let bad_gz = [
        0x1F, 0x8B, 0x08, 0x04, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0,
    ];
    assert!(inspect_archive_bytes(ArchiveFormat::Gzip, &bad_gz).is_err());

    // Gzip header with unterminated FNAME flag.
    let bad_gz_name = [
        0x1F, 0x8B, 0x08, 0x08, 0, 0, 0, 0, 0, 0, b'a', b'b', b'c', b'd', b'e', b'f', b'g', b'h',
    ];
    assert!(inspect_archive_bytes(ArchiveFormat::Gzip, &bad_gz_name).is_err());

    // Crafted tar with oversized GNU ././@LongLink payload (>4096 bytes).
    let mut hdr = [0u8; 512];
    hdr[..13].copy_from_slice(b"././@LongLink");
    hdr[100..108].copy_from_slice(b"0000644\0");
    let size = 5120u64;
    hdr[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = b'L';
    hdr[257..263].copy_from_slice(b"ustar\0");
    let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    hdr[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut tar = hdr.to_vec();
    tar.resize(512 + size as usize + 1024, b'a');
    assert!(inspect_archive_bytes(ArchiveFormat::Tar, &tar)
        .unwrap_err()
        .to_string()
        .contains("long filename"));

    // Crafted 22-byte zip claiming 50,000 entries must fail cleanly without OOM.
    let mut zip = vec![0u8; 22];
    zip[0..4].copy_from_slice(&0x0605_4B50u32.to_le_bytes());
    zip[10..12].copy_from_slice(&50_000u16.to_le_bytes());
    zip[12..16].copy_from_slice(&0u32.to_le_bytes());
    zip[16..20].copy_from_slice(&0u32.to_le_bytes());
    assert!(inspect_archive_bytes(ArchiveFormat::Zip, &zip).is_err());
}

#[test]
fn deterministic_randomized_fuzz_smoke() {
    // Deterministic Xorshift64 PRNG exercises all parsers with 3,000 mutated inputs.
    let mut state = 0x5EED_CAFE_BABE_1234u64;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let alphabet: &[char] = &[
        'a',
        'b',
        '1',
        '0',
        ' ',
        '\t',
        '\n',
        '\r',
        '"',
        '\'',
        '$',
        '{',
        '}',
        '(',
        ')',
        '[',
        ']',
        '|',
        ';',
        '#',
        '\\',
        '/',
        ':',
        '.',
        ',',
        '-',
        '+',
        '*',
        '=',
        '<',
        '>',
        '!',
        '&',
        '%',
        '_',
        '\u{00E9}',
        '\u{4E16}',
        '\u{1F680}',
    ];

    for _ in 0..3_000 {
        let len = (next_u64() % 96) as usize;
        let mut s = String::with_capacity(len);
        let mut raw = Vec::with_capacity(len);
        for _ in 0..len {
            let r = next_u64();
            s.push(alphabet[(r as usize) % alphabet.len()]);
            raw.push((r & 0xFF) as u8);
        }
        let _ = words(&s);
        let _ = tokenize(&s);
        let _ = parse_program(&s);
        let _ = block_depth(&s);
        let _ = highlight_line(&s, true);
        let _ = parse_toml(&s);
        let _ = Manifest::parse(&s);
        let _ = validate_url(&s);
        let _ = extract_version(&s);
        let _ = VersionReq::parse(&s);
        let _ = inflate_decompress(&raw, 64 * 1024);
        let _ = inspect_archive_bytes(ArchiveFormat::Gzip, &raw);
        let _ = inspect_archive_bytes(ArchiveFormat::Tar, &raw);
        let _ = inspect_archive_bytes(ArchiveFormat::Zip, &raw);
    }
}
