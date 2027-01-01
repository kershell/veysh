//! Minimal C ABI for browser WebAssembly hosting (zero `wasm-bindgen` dependency).
//! All pointer/length reads are bounds-checked before copying into Rust `Vec`/`String`.

use crate::sandbox::PlaygroundSession;
use crate::vfs::json_str;
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;

thread_local! {
    static SESSION: RefCell<PlaygroundSession> = RefCell::new(PlaygroundSession::new());
    static LAST_OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set_out(s: String) {
    LAST_OUT.with(|o| *o.borrow_mut() = s.into_bytes());
}

unsafe fn read_utf8(ptr: *const u8, len: usize) -> Result<String, ()> {
    if len == 0 {
        return Ok(String::new());
    }
    if ptr.is_null() {
        return Err(());
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf8(slice.to_vec()).map_err(|_| ())
}

#[no_mangle]
pub extern "C" fn veysh_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

#[no_mangle]
pub extern "C" fn veysh_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        unsafe { dealloc(ptr, layout) };
    }
}

#[no_mangle]
pub extern "C" fn veysh_out_ptr() -> *const u8 {
    LAST_OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn veysh_out_len() -> usize {
    LAST_OUT.with(|o| o.borrow().len())
}

#[no_mangle]
pub extern "C" fn veysh_reset() {
    SESSION.with(|s| s.borrow_mut().reset());
    set_out(String::from("{\"ok\":true}"));
}

#[no_mangle]
pub extern "C" fn veysh_eval(ptr: *const u8, len: usize) -> i32 {
    let Ok(src) = (unsafe { read_utf8(ptr, len) }) else {
        set_out(
            "{\"ok\":false,\"output\":\"\",\"error\":\"invalid UTF-8 input\",\"cwd\":\"/project\"}"
                .into(),
        );
        return 0;
    };
    let res = SESSION.with(|s| s.borrow_mut().eval(&src));
    let ok = i32::from(res.ok);
    set_out(res.to_json());
    ok
}

#[no_mangle]
pub extern "C" fn veysh_check(ptr: *const u8, len: usize) -> i32 {
    let Ok(src) = (unsafe { read_utf8(ptr, len) }) else {
        set_out(
            "{\"ok\":false,\"output\":\"\",\"error\":\"invalid UTF-8 input\",\"cwd\":\"/project\"}"
                .into(),
        );
        return 0;
    };
    let res = SESSION.with(|s| s.borrow().check_syntax(&src));
    let ok = i32::from(res.ok);
    set_out(res.to_json());
    ok
}

#[no_mangle]
pub extern "C" fn veysh_list_vfs() {
    let json = SESSION.with(|s| s.borrow().vfs.all_entries_json());
    set_out(json);
}

#[no_mangle]
pub extern "C" fn veysh_read_vfs(ptr: *const u8, len: usize) -> i32 {
    let Ok(path) = (unsafe { read_utf8(ptr, len) }) else {
        set_out("{\"ok\":false,\"content\":\"\"}".into());
        return 0;
    };
    let out = SESSION.with(|s| match s.borrow().vfs.read_file(&path) {
        Ok(content) => (
            1,
            format!("{{\"ok\":true,\"content\":{}}}", json_str(content)),
        ),
        Err(e) => (
            0,
            format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
        ),
    });
    set_out(out.1);
    out.0
}

#[no_mangle]
pub extern "C" fn veysh_write_vfs(
    path_ptr: *const u8,
    path_len: usize,
    body_ptr: *const u8,
    body_len: usize,
) -> i32 {
    let (Ok(path), Ok(body)) = (unsafe { read_utf8(path_ptr, path_len) }, unsafe {
        read_utf8(body_ptr, body_len)
    }) else {
        set_out("{\"ok\":false,\"error\":\"invalid UTF-8\"}".into());
        return 0;
    };
    let out = SESSION.with(
        |s| match s.borrow_mut().vfs.write_file(&path, &body, true) {
            Ok(p) => (1, format!("{{\"ok\":true,\"path\":{}}}", json_str(&p))),
            Err(e) => (
                0,
                format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
            ),
        },
    );
    set_out(out.1);
    out.0
}
