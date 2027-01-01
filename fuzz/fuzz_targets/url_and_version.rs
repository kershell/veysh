#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = veysh::net::validate_url(text);
        let _ = veysh::workspace::extract_version(text);
        let _ = veysh::workspace::VersionReq::parse(text);
    }
});
