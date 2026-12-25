//! The tempera color engine for the browser.
//!
//! The color, theme and export code is the terminal studio's own, included by path.
//! `call` takes one JSON request and returns one JSON reply. Each page owns its session,
//! so visitors never share state.
#![allow(dead_code, unused_imports)]

#[path = "../../../src/color/mod.rs"]
mod color;
#[path = "../../../src/theme/mod.rs"]
mod theme;
#[path = "../../../src/export"]
mod export {
    pub mod lua;
}
mod session;

use std::cell::RefCell;

use session::Session;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static REPLY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Reserve `len` bytes for the page to write a request or an image into.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` and `len` must come from one `alloc` call, and are consumed here.
unsafe fn take(ptr: *mut u8, len: usize) -> Vec<u8> {
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) }.into_vec()
}

fn reply(json: String) -> usize {
    REPLY.with_borrow_mut(|out| {
        *out = json.into_bytes();
        out.len()
    })
}

/// Where the last reply starts. It stays valid until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn reply_ptr() -> *const u8 {
    REPLY.with_borrow(|out| out.as_ptr())
}

/// Start a session. `seed` is random data from the page, as WebAssembly has none of its own.
#[unsafe(no_mangle)]
pub extern "C" fn start(seed: u32) {
    SESSION.set(Some(Session::new(u64::from(seed))));
}

/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call(ptr: *mut u8, len: usize) -> usize {
    let request = unsafe { take(ptr, len) };
    with_session(|s| s.handle(&request))
}

/// Read a PNG and build a palette from its colors.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn use_image(ptr: *mut u8, len: usize) -> usize {
    let png = unsafe { take(ptr, len) };
    with_session(|s| s.use_image(&png))
}

fn with_session(task: impl FnOnce(&mut Session) -> anyhow::Result<String>) -> usize {
    let result = SESSION.with_borrow_mut(|slot| match slot {
        Some(session) => task(session),
        None => Err(anyhow::anyhow!("the engine has not started")),
    });
    reply(result.unwrap_or_else(|e| serde_json::json!({ "error": e.to_string() }).to_string()))
}
