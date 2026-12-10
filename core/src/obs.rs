//! The OBS source as luch-recv's media and person: the picture to the plugin's decoder, the sound to OBS's mixer,
//! the pairing code and who is showing to the source's properties. Every call to the plugin goes through `Events`,
//! which stops them all, for good, when the source goes.

use crate::{clock, ffi::LuchCoreEvents};
use luch_recv::{
    desktop::{spaced, Asked, Prompt},
    media::{self, About, AudioOut, Decoder, Media, Paced, PtsClock, Shown, VideoOut},
    playout,
};
use std::{
    ffi::{c_char, CStr, CString},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex, RwLock,
    },
    time::Instant,
};

pub const IDLE: u32 = 0;
pub const CODE: u32 = 1;
pub const SHOWING: u32 = 2;

pub const LOG_ERROR: u32 = 100;
pub const LOG_WARNING: u32 = 200;
pub const LOG_INFO: u32 = 300;

/// The plugin's callbacks, called only while the source lives.
pub struct Events {
    raw: LuchCoreEvents,
    open: RwLock<bool>,
}

// SAFETY: the plugin's callbacks are made to be called from any thread (luch_core.h), and `ctx` is the plugin's,
// only passed back to them.
unsafe impl Send for Events {}
unsafe impl Sync for Events {}

impl Events {
    pub fn new(raw: LuchCoreEvents) -> Events {
        Events {
            raw,
            open: RwLock::new(true),
        }
    }

    /// Calls the plugin unless the source has gone; a call in flight finishes before `close` returns.
    fn with<R>(&self, f: impl FnOnce(&LuchCoreEvents) -> R) -> Option<R> {
        let open = self.open.read().unwrap_or_else(|e| e.into_inner());
        if !*open {
            return None;
        }
        Some(f(&self.raw))
    }

    /// No call after this returns.
    pub fn close(&self) {
        *self.open.write().unwrap_or_else(|e| e.into_inner()) = false;
    }

    pub fn log(&self, level: u32, msg: &str) {
        let line = CString::new(format!("[luch-obs] {msg}").replace('\0', " ")).unwrap_or_default();
        let logged = self.with(|e| match e.log {
            Some(log) => {
                // SAFETY: the plugin's callback with its own context and a NUL-terminated line.
                unsafe { log(e.ctx, level, line.as_ptr()) };
                true
            }
            None => false,
        });
        if logged != Some(true) {
            eprintln!("{}", line.to_string_lossy());
        }
    }

    fn state(&self, state: u32, sender: &str, code: &str) {
        let (s, c) = (cstring(sender), cstring(code));
        self.with(|e| {
            if let Some(f) = e.state {
                // SAFETY: as in `log`.
                unsafe { f(e.ctx, state, s.as_ptr(), c.as_ptr()) }
            }
        });
    }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap_or_default()
}

/// What the properties show: the code while one is up, else who is showing, else idle.
#[derive(Default)]
struct StatusNow {
    code: Option<(String, String)>,
    showing: Vec<(u64, String)>,
    next: u64,
    said: Option<(u32, String, String)>,
}

pub struct Status {
    now: Mutex<StatusNow>,
    events: Arc<Events>,
}

impl Status {
    pub fn new(events: Arc<Events>) -> Arc<Status> {
        Arc::new(Status {
            now: Mutex::new(StatusNow::default()),
            events,
        })
    }

    fn publish(&self, now: &mut StatusNow) {
        let st = match (&now.code, now.showing.last()) {
            (Some((sender, code)), _) => (CODE, sender.clone(), code.clone()),
            (None, Some((_, sender))) => (SHOWING, sender.clone(), String::new()),
            (None, None) => (IDLE, String::new(), String::new()),
        };
        if now.said.as_ref() != Some(&st) {
            self.events.state(st.0, &st.1, &st.2);
            now.said = Some(st);
        }
    }

    fn code(&self, sender: &str, code: &str) {
        let mut now = self.now.lock().unwrap();
        now.code = Some((sender.to_string(), spaced(code)));
        self.publish(&mut now);
    }

    fn code_gone(&self) {
        let mut now = self.now.lock().unwrap();
        now.code = None;
        self.publish(&mut now);
    }

    /// A picture or a sound of `sender` playing until the guard is dropped.
    fn showing(self: &Arc<Status>, sender: &str) -> Playing {
        let mut now = self.now.lock().unwrap();
        let id = now.next;
        now.next += 1;
        now.showing.push((id, sender.to_string()));
        self.publish(&mut now);
        Playing {
            status: self.clone(),
            id,
        }
    }
}

struct Playing {
    status: Arc<Status>,
    id: u64,
}

impl Drop for Playing {
    fn drop(&mut self) {
        let mut now = self.status.now.lock().unwrap();
        now.showing.retain(|(i, _)| *i != self.id);
        self.status.publish(&mut now);
    }
}

/// The person at the source: the code goes to its properties. Nothing can be asked there (an older sender without
/// encryption, a second sender while one shows): those are refused, and the log says so.
pub struct Person {
    pub status: Arc<Status>,
}

impl Prompt for Person {
    fn code(&self, sender: &str, code: &str) -> Asked {
        self.status.events.log(
            LOG_INFO,
            &format!("{sender} wants to pair: the code is in the source's properties"),
        );
        self.status.code(sender, code);
        let status = self.status.clone();
        Asked::new(Some(Box::new(move || status.code_gone()))).0
    }

    fn ask(&self, sender: &str, question: &str) -> Option<Asked> {
        self.status.events.log(
            LOG_WARNING,
            &format!("{sender} {question}: an OBS source cannot ask, refused"),
        );
        None
    }

    fn tell(&self, _key: &str, summary: &str, body: &str) {
        self.status
            .events
            .log(LOG_INFO, format!("{summary} {body}").trim());
    }
}

/// The codecs as configured, the protocol's own constants (`Decoder::mime` is static).
fn mime(m: &str) -> Option<&'static str> {
    luch_proto::session::CODECS.into_iter().find(|c| *c == m)
}

pub struct ObsMedia {
    pub events: Arc<Events>,
    pub status: Arc<Status>,
    pub codecs: Vec<&'static str>,
    pub hardware: Vec<&'static str>,
    pub max: (u32, u32),
    /// The last picture's number: each opened gets the next, so a late close of one cannot close the one after.
    pub pictures: AtomicU32,
}

impl ObsMedia {
    pub fn codecs(list: &str) -> Vec<&'static str> {
        list.split(',').filter_map(|c| mime(c.trim())).collect()
    }
}

impl Media for ObsMedia {
    fn decoders(&self) -> Vec<Decoder> {
        self.codecs
            .iter()
            .map(|&m| Decoder {
                mime: m,
                name: "ffmpeg".into(),
                hardware: self.hardware.contains(&m),
                max: None,
                ten_bit: false,
            })
            .collect()
    }

    fn sound(&self) -> Vec<&'static str> {
        media::sound_formats(media::plays_opus(), false)
    }

    fn about(&self) -> About {
        About {
            model: "OBS".into(),
            max: self.max,
            input: false,
        }
    }

    fn video(
        &self,
        codec: &str,
        msg: &serde_json::Value,
        sender: &str,
    ) -> Result<Box<dyn VideoOut>, String> {
        let codec = mime(codec)
            .filter(|c| self.codecs.contains(c))
            .ok_or_else(|| format!("no decoder for {codec}"))?;
        let w = msg["video"]["width"].as_u64().unwrap_or(0) as u32;
        let h = msg["video"]["height"].as_u64().unwrap_or(0) as u32;
        let c = cstring(codec);
        let mut name = [0 as c_char; 64];
        let id = self
            .pictures
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let opened = self.events.with(|e| match e.video_open {
            // SAFETY: the plugin's callback; `name` is as long as said.
            Some(f) => unsafe { f(e.ctx, id, c.as_ptr(), w, h, name.as_mut_ptr(), name.len()) },
            None => -1,
        });
        if opened != Some(0) {
            return Err(format!("the decoder for {codec} did not open"));
        }
        name[name.len() - 1] = 0;
        // SAFETY: NUL-terminated just above at the latest.
        let decoder = unsafe { CStr::from_ptr(name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let shown = Shown::default();
        *shown.decoder.lock().unwrap() = decoder;
        Ok(Box::new(Picture {
            events: self.events.clone(),
            id,
            wants_key: AtomicBool::new(false),
            codec,
            shown,
            clock: Mutex::new(PtsClock::new()),
            failed: AtomicU32::new(0),
            error: Mutex::new(None),
            _playing: self.status.showing(sender),
        }))
    }

    fn audio(
        &self,
        codec: &str,
        rate: u32,
        channels: u32,
        frame_ms: f64,
        sender: &str,
    ) -> Result<Box<dyn AudioOut>, String> {
        let events = self.events.clone();
        let paced = Paced::new(
            codec,
            rate,
            channels,
            frame_ms,
            30,
            Box::new(move |pcm, ch, at| {
                let ts = clock::ns_of(at);
                events.with(|e| {
                    if let Some(f) = e.audio {
                        // SAFETY: the plugin's callback; `pcm` holds that many frames.
                        unsafe { f(e.ctx, pcm.as_ptr(), (pcm.len() / ch) as u32, ch as u32, ts) }
                    }
                });
            }),
        )?;
        Ok(Box::new(Sound {
            paced,
            _playing: self.status.showing(sender),
        }))
    }
}

/// Pictures failing in a row before the session ends with `decoder_failed`: a second at 60 fps. One that fails now
/// and then (a frame after a loss, before the next IDR) is no reason to end it.
const FAILED_IN_A_ROW: u32 = 60;

/// `video_frame`'s answer for a unit the decoder skipped until a key frame (LUCH_WANTS_KEYFRAME).
pub const WANTS_KEYFRAME: i32 = -2;

struct Picture {
    events: Arc<Events>,
    id: u32,
    /// The decoder skipped the last unit waiting for a key frame.
    wants_key: AtomicBool,
    codec: &'static str,
    shown: Shown,
    clock: Mutex<PtsClock>,
    failed: AtomicU32,
    error: Mutex<Option<String>>,
    _playing: Playing,
}

/// Whether an access unit starts a picture without the ones before it: an IDR (H.264 type 5; HEVC 16 to 21) or, in
/// AV1, a sequence header.
pub fn keyframe(codec: &str, au: &[u8]) -> bool {
    match codec {
        media::AV1 => {
            let mut i = 0;
            while i < au.len() {
                let h = au[i];
                let ext = (h >> 2) & 1 == 1;
                let kind = (h >> 3) & 0xf;
                if kind == 1 {
                    return true;
                }
                if (h >> 1) & 1 == 0 {
                    return false; // no size: the rest is this OBU
                }
                let mut at = i + 1 + ext as usize;
                let (mut size, mut shift) = (0usize, 0);
                loop {
                    let Some(&b) = au.get(at) else { return false };
                    at += 1;
                    size |= ((b & 0x7f) as usize) << shift;
                    shift += 7;
                    if b & 0x80 == 0 || shift > 56 {
                        break;
                    }
                }
                i = at.saturating_add(size);
            }
            false
        }
        _ => {
            let hevc = codec == media::HEVC;
            au.windows(4).any(|w| {
                if w[0] != 0 || w[1] != 0 || w[2] != 1 {
                    return false;
                }
                if hevc {
                    (16..=21).contains(&((w[3] >> 1) & 0x3f))
                } else {
                    w[3] & 0x1f == 5
                }
            })
        }
    }
}

impl VideoOut for Picture {
    fn push(&self, au: &[u8], pts_us: u32) {
        let arrived = Instant::now();
        let ts = clock::ns_of(self.clock.lock().unwrap().at(pts_us, arrived));
        let key = keyframe(self.codec, au);
        // Each SPS told the stream has no reordering, as luch-recv does for its decoders: none holds a picture back.
        let fixed;
        let au = if self.codec == media::AVC {
            fixed = luch_proto::h264::low_delay_access_unit(au);
            fixed.as_deref().unwrap_or(au)
        } else {
            au
        };
        let n = self.events.with(|e| match e.video_frame {
            // SAFETY: the plugin's callback with the unit's bytes.
            Some(f) => unsafe { f(e.ctx, self.id, au.as_ptr(), au.len(), key as i32, ts) },
            None => 0,
        });
        let Some(n) = n else { return };
        self.wants_key.store(n == WANTS_KEYFRAME, Ordering::Relaxed);
        if n == WANTS_KEYFRAME {
            return;
        }
        if n < 0 {
            if self.failed.fetch_add(1, Ordering::Relaxed) + 1 >= FAILED_IN_A_ROW {
                *self.error.lock().unwrap() = Some(format!(
                    "{} pictures in a row did not decode ({})",
                    FAILED_IN_A_ROW,
                    self.shown.decoder.lock().unwrap()
                ));
            }
            return;
        }
        self.failed.store(0, Ordering::Relaxed);
        let n = n as u32;
        self.shown.frames.fetch_add(n, Ordering::Relaxed);
        if n > 0 {
            let us = arrived.elapsed().as_micros() as u64;
            self.shown
                .latency_us
                .fetch_add(us * n as u64, Ordering::Relaxed);
            self.shown.timed.fetch_add(n, Ordering::Relaxed);
        }
    }

    fn error(&self) -> Option<(String, bool)> {
        self.error.lock().unwrap().clone().map(|e| (e, false))
    }

    fn shown(&self) -> &Shown {
        &self.shown
    }

    fn wants_keyframe(&self) -> bool {
        self.wants_key.load(Ordering::Relaxed)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.events.with(|e| {
            if let Some(f) = e.video_close {
                // SAFETY: the plugin's callback.
                unsafe { f(e.ctx, self.id) }
            }
        });
    }
}

struct Sound {
    paced: Paced,
    _playing: Playing,
}

impl AudioOut for Sound {
    fn push(&self, seq: u32, pts: u32, packet: &[u8]) {
        self.paced.push(seq, pts, packet)
    }
    fn push_copy(&self, seq: u32, pts: u32, packet: &[u8], back_us: i32) {
        self.paced.push_copy(seq, pts, packet, back_us)
    }
    fn stats(&self) -> playout::Stats {
        self.paced.stats()
    }
    fn error(&self) -> Option<(String, bool)> {
        None
    }
    fn shown(&self) -> &Shown {
        self.paced.shown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_are_told_by_their_units() {
        assert!(keyframe(
            media::AVC,
            &[0, 0, 0, 1, 9, 0xf0, 0, 0, 1, 0x67, 0, 0, 1, 0x65]
        ));
        assert!(!keyframe(media::AVC, &[0, 0, 0, 1, 9, 0xf0, 0, 0, 1, 0x41]));
        // HEVC IDR_W_RADL (19) and a trailing picture (1).
        assert!(keyframe(media::HEVC, &[0, 0, 0, 1, 19 << 1, 1]));
        assert!(!keyframe(media::HEVC, &[0, 0, 0, 1, 1 << 1, 1]));
        // AV1: a sequence header OBU (type 1, with a size), or only a frame OBU (type 6).
        assert!(keyframe(media::AV1, &[0x0a, 1, 0, 0x32, 1, 0]));
        assert!(!keyframe(media::AV1, &[0x32, 2, 0, 0]));
    }

    #[test]
    fn only_the_protocols_codecs_are_taken() {
        assert_eq!(
            ObsMedia::codecs("video/avc, video/av01,video/vp9,"),
            vec![media::AVC, media::AV1]
        );
    }
}
