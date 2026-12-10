//! luch-obs-core: a Luch receiver for the OBS source. luch-recv's network side (control, pairing with a code, TLS,
//! sealed media, sessions, the sound's playout) with this crate's own media and person: each access unit goes to the
//! plugin's decoder (`video_frame`), the sound to OBS's mixer 5 ms at a time (`audio`), the pairing code to the
//! source's properties (`state`). The C ABI is `include/luch_core.h`.

mod announce;
mod clock;
mod ffi;
mod obs;

pub use ffi::*;
