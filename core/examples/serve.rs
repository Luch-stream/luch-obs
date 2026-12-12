//! The receiver core alone, for checks against real senders (luchd's `real_receiver` test): listens on
//! 127.0.0.1 (or ADDRESS), writes the pairing code to CODE_FILE when it shows one, counts what it gets, and stops
//! after SECONDS.
//!
//!     serve CODE_FILE SECONDS [ADDRESS]

use luch_obs_core::*;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

static UNITS: AtomicUsize = AtomicUsize::new(0);
static SOUND: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn open(
    _: *mut c_void,
    _: u32,
    c: *const c_char,
    w: u32,
    h: u32,
    _: *mut c_char,
    _: usize,
) -> i32 {
    eprintln!(
        "SERVE picture {} {w}x{h}",
        CStr::from_ptr(c).to_string_lossy()
    );
    0
}
unsafe extern "C" fn frame(_: *mut c_void, _: u32, _: *const u8, _: usize, _: i32, _: u64) -> i32 {
    UNITS.fetch_add(1, Ordering::Relaxed);
    0
}
unsafe extern "C" fn close(_: *mut c_void, _: u32) {
    eprintln!("SERVE picture closed");
}
unsafe extern "C" fn audio(_: *mut c_void, _: *const i16, n: u32, _: u32, _: u64) {
    SOUND.fetch_add(n as usize, Ordering::Relaxed);
}
unsafe extern "C" fn state(ctx: *mut c_void, st: u32, sender: *const c_char, code: *const c_char) {
    let file = &*(ctx as *const String);
    let (sender, code) = (
        CStr::from_ptr(sender).to_string_lossy(),
        CStr::from_ptr(code).to_string_lossy(),
    );
    eprintln!("SERVE state {st} {sender} {code}");
    if st == LUCH_STATE_CODE {
        let _ = std::fs::write(file, code.replace(' ', ""));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("usage: serve CODE_FILE SECONDS [ADDRESS]");
        std::process::exit(2);
    }
    let file: &'static String = Box::leak(Box::new(a[0].clone()));
    let seconds: u64 = a[1].parse().expect("seconds");
    let dir = std::env::temp_dir().join(format!("luch-obs-serve-{}", std::process::id()));
    let c = |s: &str| CString::new(s).unwrap();
    let (name, d, codecs, hw, listen) = (
        c("OBS: Serve"),
        c(dir.to_str().unwrap()),
        c("video/avc,video/hevc,video/av01"),
        c(""),
        c(a.get(2).map_or("127.0.0.1", |s| s.as_str())),
    );
    let config = LuchCoreConfig {
        name: name.as_ptr(),
        dir: d.as_ptr(),
        codecs: codecs.as_ptr(),
        hw_codecs: hw.as_ptr(),
        max_width: 0,
        max_height: 0,
        announce: 0,
        listen: listen.as_ptr(),
        iface: std::ptr::null(),
    };
    let events = LuchCoreEvents {
        ctx: file as *const String as *mut c_void,
        video_open: Some(open),
        video_frame: Some(frame),
        video_close: Some(close),
        audio: Some(audio),
        state: Some(state),
        log: None,
    };
    // SAFETY: valid config and events for the life of the core.
    let core = unsafe { luch_core_start(&config, &events) };
    assert!(!core.is_null());
    // SAFETY: a live core.
    eprintln!("SERVE TLS port {}", unsafe { luch_core_tls_port(core) });
    std::thread::sleep(Duration::from_secs(seconds));
    // SAFETY: stopped once.
    unsafe { luch_core_stop(core) };
    eprintln!(
        "SERVE got {} access units, {} sound frames",
        UNITS.load(Ordering::Relaxed),
        SOUND.load(Ordering::Relaxed)
    );
    let _ = std::fs::remove_dir_all(dir);
}
