//! The OBS source's receiver core end to end, through its C ABI as the plugin calls it: a sender made of luchd's
//! parts (luch-recv's `testing`) pairs with the code the core shows, mirrors a real H.264 stream (tests/fixtures,
//! x264 with delimiters) with Opus sound, and comes back without a code once paired. The callbacks stand in for
//! the plugin's FFmpeg decoder and OBS's mixer.

use luch_obs_core::*;
use luch_recv::testing::{self, Laptop};
use serde_json::json;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default, Debug)]
struct Rec {
    opened: Vec<(String, u32, u32)>,
    pictures: Vec<u32>, // each opened picture's number
    closed_pictures: Vec<u32>,
    /// Stands in for a decoder that lost its key frame: every other unit is skipped as LUCH_WANTS_KEYFRAME.
    wants_key: bool,
    frames: Vec<(usize, bool, u64, bool)>, // length, keyframe, ts, starts with a start code
    closed: usize,
    audio: Vec<(u32, u32, u64, bool)>, // frames, channels, ts, loud
    states: Vec<(u32, String, String)>,
    calls: usize,
}

fn rec(ctx: *mut c_void) -> &'static Mutex<Rec> {
    // SAFETY: the tests pass a leaked Mutex<Rec> as the context.
    unsafe { &*(ctx as *const Mutex<Rec>) }
}

fn lock(ctx: *mut c_void) -> std::sync::MutexGuard<'static, Rec> {
    rec(ctx).lock().unwrap_or_else(|e| e.into_inner())
}

fn mono_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid timespec to fill.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

unsafe extern "C" fn video_open(
    ctx: *mut c_void,
    picture: u32,
    codec: *const c_char,
    w: u32,
    h: u32,
    decoder: *mut c_char,
    len: usize,
) -> i32 {
    let codec = CStr::from_ptr(codec).to_string_lossy().into_owned();
    let name = b"test-decoder\0";
    std::ptr::copy_nonoverlapping(name.as_ptr() as *const c_char, decoder, name.len().min(len));
    let mut r = lock(ctx);
    r.calls += 1;
    r.opened.push((codec, w, h));
    r.pictures.push(picture);
    0
}

unsafe extern "C" fn video_frame(
    ctx: *mut c_void,
    _picture: u32,
    data: *const u8,
    len: usize,
    keyframe: i32,
    ts: u64,
) -> i32 {
    let d = std::slice::from_raw_parts(data, len);
    let mut r = lock(ctx);
    r.calls += 1;
    r.frames.push((
        len,
        keyframe != 0,
        ts,
        d.starts_with(&[0, 0, 0, 1]) || d.starts_with(&[0, 0, 1]),
    ));
    if r.wants_key && keyframe == 0 {
        return LUCH_WANTS_KEYFRAME;
    }
    1
}

unsafe extern "C" fn video_close(ctx: *mut c_void, picture: u32) {
    let mut r = lock(ctx);
    r.calls += 1;
    r.closed += 1;
    r.closed_pictures.push(picture);
}

unsafe extern "C" fn audio(ctx: *mut c_void, pcm: *const i16, frames: u32, ch: u32, ts: u64) {
    let s = std::slice::from_raw_parts(pcm, (frames * ch) as usize);
    let loud = s.iter().any(|v| v.unsigned_abs() > 1000);
    let mut r = lock(ctx);
    r.calls += 1;
    r.audio.push((frames, ch, ts, loud));
}

unsafe extern "C" fn state(ctx: *mut c_void, st: u32, sender: *const c_char, code: *const c_char) {
    let sender = CStr::from_ptr(sender).to_string_lossy().into_owned();
    let code = CStr::from_ptr(code).to_string_lossy().into_owned();
    let mut r = lock(ctx);
    r.calls += 1;
    r.states.push((st, sender, code));
}

struct Started {
    core: *mut LuchCore,
    rec: &'static Mutex<Rec>,
    dir: std::path::PathBuf,
}

fn start(name: &str) -> Started {
    start_on(name, "127.0.0.1")
}

fn start_on(name: &str, listen: &str) -> Started {
    let dir = std::env::temp_dir().join(format!("luch-obs-e2e-{}", uuid()));
    let rec: &'static Mutex<Rec> = Box::leak(Box::default());
    let events = LuchCoreEvents {
        ctx: rec as *const _ as *mut c_void,
        video_open: Some(video_open),
        video_frame: Some(video_frame),
        video_close: Some(video_close),
        audio: Some(audio),
        state: Some(state),
        log: None,
    };
    let (name, d) = (
        CString::new(name).unwrap(),
        CString::new(dir.to_str().unwrap()).unwrap(),
    );
    let (codecs, hw, listen) = (
        CString::new("video/avc").unwrap(),
        CString::new("").unwrap(),
        CString::new(listen).unwrap(),
    );
    let config = LuchCoreConfig {
        name: name.as_ptr(),
        dir: d.as_ptr(),
        codecs: codecs.as_ptr(),
        hw_codecs: hw.as_ptr(),
        max_width: 1920,
        max_height: 1080,
        announce: 0,
        listen: listen.as_ptr(),
        iface: std::ptr::null(),
    };
    // SAFETY: valid config and events; the strings outlive the call (the core copies them).
    let core = unsafe { luch_core_start(&config, &events) };
    assert!(!core.is_null(), "the core listens");
    Started { core, rec, dir }
}

fn uuid() -> String {
    format!("{}-{:?}", std::process::id(), Instant::now())
        .replace(|c: char| !c.is_ascii_alphanumeric(), "")
}

/// The code the core showed, digits only, once it shows one.
async fn code(rec: &'static Mutex<Rec>) -> Option<String> {
    for _ in 0..100 {
        if let Some((_, _, c)) = rec
            .lock()
            .unwrap()
            .states
            .iter()
            .rev()
            .find(|s| s.0 == LUCH_STATE_CODE)
        {
            return Some(c.replace(' ', ""));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sender_pairs_mirrors_with_sound_and_comes_back_without_a_code() {
    let s = start("OBS: Test");
    // SAFETY: a live core.
    let port = unsafe { luch_core_tls_port(s.core) };
    assert!(port > 0);
    let host: IpAddr = [127, 0, 0, 1].into();
    let me = Laptop::new();
    let rec = s.rec;
    let (mut c, welcome) = testing::pair(host, port, &me, || code(rec)).await.unwrap();
    assert_eq!(welcome["name"], "OBS: Test");
    assert_eq!(welcome["model"], "OBS");
    assert_eq!(welcome["max"], "1920x1080");
    assert_eq!(welcome["decoders"], json!(["video/avc"]));
    assert!(
        welcome.get("input").is_none(),
        "an OBS source takes no keys: {welcome}"
    );
    {
        let r = rec.lock().unwrap();
        let st = r.states.iter().find(|s| s.0 == LUCH_STATE_CODE).unwrap();
        assert_eq!(st.1, "Linux Laptop");
        assert_eq!(st.2.len(), 7, "shown as \"123 456\": {}", st.2);
        assert_eq!(
            r.states.last().unwrap().0,
            LUCH_STATE_IDLE,
            "the code goes once paired"
        );
    }

    c.send(json!({"t": "start", "mode": "mirror",
        "video": {"codec": "video/avc", "width": 320, "height": 240, "fps": 30},
        "audio": {"codec": "audio/opus", "rate": 48000, "channels": 2, "frame_ms": 5}}))
        .await;
    let ready = c.until("ready").await.unwrap();
    let mut video = testing::Media::new(&ready, "video_port", host).unwrap();
    let mut sound = testing::Media::new(&ready, "audio_port", host).unwrap();
    let aus = testing::h264_access_units(include_bytes!("fixtures/testsrc-320x240.h264"));
    assert_eq!(aus.len(), 60);
    let packets = testing::opus_tone(400, 5).unwrap();
    let stalls = testing::Stalls::watch();
    let t0 = Instant::now();
    let began = mono_ns();
    for (k, p) in packets.iter().enumerate() {
        let due = t0 + Duration::from_millis(5 * k as u64);
        if let Some(w) = due.checked_duration_since(Instant::now()) {
            tokio::time::sleep(w).await;
        }
        sound.audio(p, false, k as u32 * 5_000);
        // 30 fps: a picture every 33.3 ms, about every 7th sound packet.
        let i = k * 3 / 20;
        if k * 3 % 20 < 3 && i < aus.len() {
            video.video(&aus[i].0, aus[i].1, i as u32 * 33_333);
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    {
        let r = rec.lock().unwrap();
        assert_eq!(r.opened, vec![("video/avc".to_string(), 320, 240)]);
        assert_eq!(r.frames.len(), 60, "every access unit reached the decoder");
        assert!(r.frames[0].1, "the first is the IDR");
        assert!(r.frames.iter().all(|f| f.3), "Annex B");
        let now = mono_ns();
        for w in r.frames.windows(2) {
            assert!(w[1].2 >= w[0].2, "pictures in order of their time");
        }
        assert!(
            r.frames[0].2 >= began - 300_000_000 && r.frames.last().unwrap().2 <= now + 300_000_000,
            "on CLOCK_MONOTONIC (os_gettime_ns)"
        );
        assert!(r.audio.iter().all(|a| a.0 == 240 && a.1 == 2));
        assert!(r.audio.windows(2).all(|w| w[1].2 >= w[0].2 + 5_000_000));
        assert!(r.audio.iter().any(|a| a.3), "the tone decoded");
        // What only time spoils, judged when the machine kept time.
        if stalls.kept() {
            // The sender's spacing kept: 59 frames of 33.3 ms between the first and the last.
            let span = r.frames.last().unwrap().2 - r.frames[0].2;
            assert!(
                (span as i64 - 1_966_647_000).abs() < 50_000_000,
                "span {span}"
            );
            assert!(r.audio.len() >= 300, "5 ms each 5 ms: {}", r.audio.len());
            let loud = r.audio.iter().filter(|a| a.3).count();
            assert!(loud >= 250, "the tone decoded: {loud} of {}", r.audio.len());
        }
        assert!(r
            .states
            .iter()
            .any(|s| s.0 == LUCH_STATE_SHOWING && s.1 == "Linux Laptop"));
    }
    c.send(json!({"t": "stop"})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    {
        let r = rec.lock().unwrap();
        assert_eq!(r.closed, 1, "the picture closed");
        assert_eq!(
            r.closed_pictures, r.pictures,
            "the one opened, by its number"
        );
        assert_eq!(r.states.last().unwrap().0, LUCH_STATE_IDLE);
    }
    c.send(json!({"t": "bye"})).await;
    drop(c);

    // Paired: in at once, no code.
    let mut again = testing::Channel::tls(host, port, &me).await.unwrap();
    again.hello(false, &["mirror"]).await;
    assert_eq!(again.until("welcome").await.unwrap()["v"], 1);
    let codes = rec
        .lock()
        .unwrap()
        .states
        .iter()
        .filter(|s| s.0 == LUCH_STATE_CODE)
        .count();
    assert_eq!(codes, 1, "no second code");
    drop(again);

    // SAFETY: a live core, stopped once.
    unsafe { luch_core_stop(s.core) };
    let calls = rec.lock().unwrap().calls;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(rec.lock().unwrap().calls, calls, "nothing after stop");

    let d = CString::new(s.dir.to_str().unwrap()).unwrap();
    // SAFETY: a valid path; the string freed by its own function.
    unsafe {
        let p = luch_core_paired(d.as_ptr());
        assert!(CStr::from_ptr(p).to_str().unwrap().contains("Linux Laptop"));
        luch_core_free_string(p);
        assert_eq!(luch_core_forget_all(d.as_ptr()), 1);
        assert_eq!(luch_core_forget_all(d.as_ptr()), 0);
    }
    let _ = std::fs::remove_dir_all(&s.dir);
}

/// A decoder that skips units until a key frame (it went from the GPU to the processor mid-stream) has the sender
/// asked for one again and again, and the session goes on: skipped units are no failures.
#[tokio::test(flavor = "multi_thread")]
async fn a_decoder_without_a_key_frame_has_one_asked_for() {
    let s = start("OBS: Key");
    // SAFETY: a live core.
    let port = unsafe { luch_core_tls_port(s.core) };
    let host: IpAddr = [127, 0, 0, 1].into();
    let me = Laptop::new();
    let rec = s.rec;
    let (mut c, _) = testing::pair(host, port, &me, || code(rec)).await.unwrap();
    c.send(json!({"t": "start", "mode": "mirror",
        "video": {"codec": "video/avc", "width": 320, "height": 240, "fps": 30}}))
        .await;
    let ready = c.until("ready").await.unwrap();
    let mut video = testing::Media::new(&ready, "video_port", host).unwrap();
    let aus = testing::h264_access_units(include_bytes!("fixtures/testsrc-320x240.h264"));
    // The stream's IDR first, and the key frame asked with `ready` read: the stream itself then wants nothing.
    video.video(&aus[0].0, true, 0);
    let read = Instant::now() + Duration::from_millis(500);
    while let Some(w) = read.checked_duration_since(Instant::now()) {
        let _ = tokio::time::timeout(w, c.recv()).await;
    }
    rec.lock().unwrap().wants_key = true;
    // Two seconds of pictures that are not key frames: more than the 60 failures that would end a session.
    let (mut asked, mut ended) = (0, false);
    let t0 = Instant::now();
    for k in 0..90u32 {
        let i = 1 + (k as usize % 29);
        assert!(!aus[i].1);
        video.video(&aus[i].0, false, (k + 1) * 22_222);
        let due = t0 + Duration::from_millis(22 * (k as u64 + 1));
        while let Some(w) = due.checked_duration_since(Instant::now()) {
            match tokio::time::timeout(w, c.recv()).await {
                Ok(Some(v)) if v["t"] == "keyframe" => asked += 1,
                // The receiver ends a session it cannot show with `stop` (by: receiver, decoder_failed).
                Ok(Some(v)) if v["t"] == "stop" || v["t"] == "error" => ended = true,
                _ => {}
            }
        }
    }
    assert!(!ended, "skipped units end no session");
    assert_eq!(rec.lock().unwrap().closed, 0, "the picture still open");
    // Every 300 ms: about 6 in two seconds, not one a unit.
    assert!(
        (4..=9).contains(&asked),
        "asked {asked} times in two seconds"
    );
    // SAFETY: a live core, stopped once.
    unsafe { luch_core_stop(s.core) };
    let _ = std::fs::remove_dir_all(&s.dir);
}

/// Two sources are two receivers: their own ports, ids and pins.
#[tokio::test(flavor = "multi_thread")]
async fn two_sources_are_two_receivers() {
    let (a, b) = (start("OBS: A"), start("OBS: B"));
    // SAFETY: live cores, stopped once.
    unsafe {
        assert_ne!(luch_core_tls_port(a.core), luch_core_tls_port(b.core));
        assert_ne!(luch_core_plain_port(a.core), luch_core_plain_port(b.core));
        let id = |d: &std::path::Path| std::fs::read_to_string(d.join("receiver-id")).unwrap();
        assert_ne!(id(&a.dir), id(&b.dir));
        luch_core_stop(a.core);
        luch_core_stop(b.core);
    }
    let _ = std::fs::remove_dir_all(&a.dir);
    let _ = std::fs::remove_dir_all(&b.dir);
}

/// Listening on every address is both families on the same ports (PROTOCOL.md 2): a sender that took the receiver's
/// IPv6 address from mDNS is not refused (the field report: 0.1.1 listened on IPv4 alone and announced IPv6 too).
#[tokio::test(flavor = "multi_thread")]
async fn on_every_address_it_takes_ipv4_and_ipv6() {
    let s = start_on("OBS: Both", "");
    // SAFETY: a live core.
    let (plain, tls) = unsafe { (luch_core_plain_port(s.core), luch_core_tls_port(s.core)) };
    for port in [plain, tls] {
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("IPv4");
        if std::net::TcpListener::bind("[::1]:0").is_ok() {
            tokio::net::TcpStream::connect(("::1", port))
                .await
                .expect("IPv6 on the same port");
        }
    }
    // SAFETY: started above, stopped once.
    unsafe { luch_core_stop(s.core) };
}
