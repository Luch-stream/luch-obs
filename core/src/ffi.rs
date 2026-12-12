//! The C ABI (include/luch_core.h). Nothing unwinds into C: a panic in a call is caught and the call fails.

use crate::{
    announce,
    obs::{Events, ObsMedia, Person, Status, LOG_ERROR, LOG_INFO, LOG_WARNING},
};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    net::Ipv4Addr,
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    sync::{atomic::AtomicU32, Arc},
    time::Duration,
};

pub const LUCH_STATE_IDLE: u32 = crate::obs::IDLE;
pub const LUCH_STATE_CODE: u32 = crate::obs::CODE;
pub const LUCH_STATE_SHOWING: u32 = crate::obs::SHOWING;
pub const LUCH_WANTS_KEYFRAME: i32 = crate::obs::WANTS_KEYFRAME;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LuchCoreEvents {
    pub ctx: *mut c_void,
    pub video_open: Option<
        unsafe extern "C" fn(*mut c_void, u32, *const c_char, u32, u32, *mut c_char, usize) -> i32,
    >,
    pub video_frame:
        Option<unsafe extern "C" fn(*mut c_void, u32, *const u8, usize, i32, u64) -> i32>,
    pub video_close: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    pub audio: Option<unsafe extern "C" fn(*mut c_void, *const i16, u32, u32, u64)>,
    pub state: Option<unsafe extern "C" fn(*mut c_void, u32, *const c_char, *const c_char)>,
    pub log: Option<unsafe extern "C" fn(*mut c_void, u32, *const c_char)>,
}

#[repr(C)]
pub struct LuchCoreConfig {
    pub name: *const c_char,
    pub dir: *const c_char,
    pub codecs: *const c_char,
    pub hw_codecs: *const c_char,
    pub max_width: u32,
    pub max_height: u32,
    pub announce: i32,
    pub listen: *const c_char,
    /// The interface to announce on, chosen in the source's properties: NULL or "" for the automatic choice.
    pub iface: *const c_char,
}

pub struct LuchCore {
    rt: Option<tokio::runtime::Runtime>,
    running: Option<luch_recv::Running>,
    announced: Option<announce::Announced>,
    events: Arc<Events>,
    tls_port: u16,
    plain_port: u16,
}

/// A C string, or "" for NULL.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

/// Starts a receiver; NULL when it cannot listen.
///
/// # Safety
/// `config` and `events` point to valid structures whose strings are NUL-terminated (or NULL); the callbacks may be
/// called from any thread until `luch_core_stop`.
#[no_mangle]
pub unsafe extern "C" fn luch_core_start(
    config: *const LuchCoreConfig,
    events: *const LuchCoreEvents,
) -> *mut LuchCore {
    if config.is_null() || events.is_null() {
        return std::ptr::null_mut();
    }
    let (config, events) = (&*config, *events);
    let name = text(config.name);
    let dir = PathBuf::from(text(config.dir));
    let codecs = ObsMedia::codecs(&text(config.codecs));
    let hardware = ObsMedia::codecs(&text(config.hw_codecs));
    let listen = text(config.listen);
    let iface = Some(text(config.iface)).filter(|i| !i.is_empty());
    let max = match (config.max_width, config.max_height) {
        (0, _) | (_, 0) => (3840, 2160),
        s => s,
    };
    let announce = config.announce != 0;
    let events = Arc::new(Events::new(events));
    let ev = events.clone();
    catch_unwind(AssertUnwindSafe(move || {
        start(
            name,
            dir,
            codecs,
            hardware,
            (listen, iface),
            max,
            announce,
            ev,
        )
    }))
    .unwrap_or_else(|_| {
        events.log(LOG_ERROR, "the receiver panicked while starting");
        events.close();
        std::ptr::null_mut()
    })
}

#[allow(clippy::too_many_arguments)]
fn start(
    name: String,
    dir: PathBuf,
    codecs: Vec<&'static str>,
    hardware: Vec<&'static str>,
    (listen, iface): (String, Option<String>),
    max: (u32, u32),
    announce: bool,
    events: Arc<Events>,
) -> *mut LuchCore {
    let listen: Ipv4Addr = if listen.is_empty() {
        Ipv4Addr::UNSPECIFIED
    } else {
        match listen.parse() {
            Ok(a) => a,
            Err(_) => {
                events.log(
                    LOG_ERROR,
                    &format!("not an IPv4 address to listen on: {listen}"),
                );
                events.close();
                return std::ptr::null_mut();
            }
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        events.log(
            LOG_ERROR,
            &format!("cannot keep the receiver in {}: {e}", dir.display()),
        );
        events.close();
        return std::ptr::null_mut();
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("luch-obs")
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            events.log(LOG_ERROR, &format!("no runtime: {e}"));
            events.close();
            return std::ptr::null_mut();
        }
    };
    let status = Status::new(events.clone());
    let media = Arc::new(ObsMedia {
        events: events.clone(),
        status: status.clone(),
        codecs,
        hardware,
        max,
        pictures: AtomicU32::new(0),
    });
    let opts = luch_recv::Options {
        dir,
        name: name.clone(),
        allow_plain: false,
        announce: false,
        listen,
        plain_port: luch_proto::CONTROL_PORT,
        tls_port: 47802,
        media,
    };
    let person = Arc::new(Person { status });
    // Started on the runtime's own threads and waited for here: the caller may be on another runtime (a test).
    let (tx, rx) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let _ = tx.send(luch_recv::start(opts, person).await);
    });
    let running = match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            events.log(LOG_ERROR, &format!("cannot listen: {e}"));
            events.close();
            stop_runtime(rt, None);
            return std::ptr::null_mut();
        }
        Err(_) => {
            events.log(LOG_ERROR, "the receiver did not start");
            events.close();
            stop_runtime(rt, None);
            return std::ptr::null_mut();
        }
    };
    let (tls_port, plain_port) = (running.tls_port, running.plain_port);
    let announced = if announce {
        let rx = &running.receiver;
        let decoders: Vec<&str> = rx
            .caps
            .decoders
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        let txt = luch_recv::txt_of("OBS", &rx.id, &rx.name, &decoders, tls_port);
        let ev = events.clone();
        let log = Box::new(move |line: &str| ev.log(LOG_INFO, line));
        match announce::announce(&name, plain_port, &txt, listen, iface, log) {
            Ok(a) => {
                events.log(
                    LOG_INFO,
                    &if a.on.addrs.is_empty() {
                        "not announced yet: no address on a network (announced once there is one)"
                            .to_string()
                    } else {
                        format!("announced on {}", announce::said(&a.on))
                    },
                );
                Some(a)
            }
            Err(e) => {
                events.log(
                    LOG_WARNING,
                    &format!(
                        "cannot announce on the network ({e}); senders must be given the address"
                    ),
                );
                None
            }
        }
    } else {
        None
    };
    events.log(
        LOG_INFO,
        &format!(
            "\"{name}\" listens on port {plain_port}, TLS {tls_port}{}",
            if announced.is_some() {
                ", announced"
            } else {
                ""
            }
        ),
    );
    Box::into_raw(Box::new(LuchCore {
        rt: Some(rt),
        running: Some(running),
        announced,
        events,
        tls_port,
        plain_port,
    }))
}

/// Ends the runtime on a thread of its own (dropping a runtime on another runtime's thread is refused): every task
/// dropped, so every session's threads joined, or 3 s at most.
fn stop_runtime(rt: tokio::runtime::Runtime, running: Option<luch_recv::Running>) {
    let _ = std::thread::Builder::new()
        .name("luch-obs-stop".into())
        .spawn(move || {
            drop(running);
            rt.shutdown_timeout(Duration::from_secs(3));
        })
        .map(|t| t.join());
}

/// # Safety
/// `core` is NULL or a live core.
#[no_mangle]
pub unsafe extern "C" fn luch_core_tls_port(core: *const LuchCore) -> u16 {
    core.as_ref().map_or(0, |c| c.tls_port)
}

/// # Safety
/// `core` is NULL or a live core.
#[no_mangle]
pub unsafe extern "C" fn luch_core_plain_port(core: *const LuchCore) -> u16 {
    core.as_ref().map_or(0, |c| c.plain_port)
}

/// # Safety
/// `core` is NULL or a live core, not used after this.
#[no_mangle]
pub unsafe extern "C" fn luch_core_stop(core: *mut LuchCore) {
    if core.is_null() {
        return;
    }
    let mut core = Box::from_raw(core);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // First no more calls into the plugin (one in flight finishes), then the network.
        core.events.close();
        drop(core.announced.take());
        if let Some(rt) = core.rt.take() {
            stop_runtime(rt, core.running.take());
        }
    }));
}

fn gate(dir: *const c_char) -> Option<luch_recv::gate::Gate> {
    if dir.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated path from the caller.
    let dir = PathBuf::from(unsafe { text(dir) });
    Some(luch_recv::gate::Gate::load(Some(dir.join("paired.json"))))
}

/// # Safety
/// `dir` is NULL or a NUL-terminated path.
#[no_mangle]
pub unsafe extern "C" fn luch_core_forget_all(dir: *const c_char) -> u32 {
    catch_unwind(|| gate(dir).map_or(0, |mut g| g.forget(None) as u32)).unwrap_or(0)
}

/// # Safety
/// `dir` is NULL or a NUL-terminated path; the result is freed with `luch_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn luch_core_paired(dir: *const c_char) -> *mut c_char {
    let names = catch_unwind(|| {
        gate(dir)
            .map(|g| {
                g.paired()
                    .into_iter()
                    .map(|s| s.name)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    })
    .unwrap_or_default();
    CString::new(names.replace('\0', " "))
        .unwrap_or_default()
        .into_raw()
}

/// The interfaces the source's properties offer to announce on, one name a line (announce::choices), in a string
/// to free with `luch_core_free_string`.
#[no_mangle]
pub extern "C" fn luch_core_interfaces() -> *mut c_char {
    let names =
        catch_unwind(|| announce::choices(&luch_recv::interfaces()).join("\n")).unwrap_or_default();
    CString::new(names.replace('\0', " "))
        .unwrap_or_default()
        .into_raw()
}

/// # Safety
/// `s` is NULL or came from `luch_core_paired` or `luch_core_interfaces`.
#[no_mangle]
pub unsafe extern "C" fn luch_core_free_string(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub extern "C" fn luch_core_version() -> *const c_char {
    concat!("luch-obs-core ", env!("CARGO_PKG_VERSION"), "\0")
        .as_ptr()
        .cast()
}
