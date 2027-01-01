#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = veysh::words(text);
        let _ = veysh::tokenize(text);
        let _ = veysh::parse_program(text);
        let _ = veysh::block_depth(text);
        let _ = veysh::highlight::highlight_line(text, true);
    }
});
