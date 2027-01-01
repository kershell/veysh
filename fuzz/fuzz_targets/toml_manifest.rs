#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = veysh::toml_lite::parse_toml(text);
        let _ = veysh::workspace::Manifest::parse(text);
    }
});
