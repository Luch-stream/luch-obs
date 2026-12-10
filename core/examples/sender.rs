//! A sender for the smoke test (tests/smoke): pairs with the receiver at 127.0.0.1:PORT, the code read from a
//! file the test writes once the source shows it, then mirrors an H.264 file with an Opus tone for SECONDS.
//!
//!     sender PORT CODE_FILE FIXTURE.h264 SECONDS

use luch_recv::testing::{self, Laptop};
use serde_json::json;
use std::{
    net::IpAddr,
    time::{Duration, Instant},
};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 4 {
        eprintln!("usage: sender PORT CODE_FILE FIXTURE.h264 SECONDS");
        std::process::exit(2);
    }
    let port: u16 = a[0].parse().expect("a port");
    let code_file = a[1].clone();
    let aus = testing::h264_access_units(&std::fs::read(&a[2]).expect("the fixture"));
    let seconds: u64 = a[3].parse().expect("seconds");
    let host: IpAddr = [127, 0, 0, 1].into();
    let me = Laptop::new();
    let (mut c, welcome) = testing::pair(host, port, &me, || async {
        for _ in 0..200 {
            if let Ok(code) = std::fs::read_to_string(&code_file) {
                return Some(code.trim().replace(' ', ""));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        None
    })
    .await
    .unwrap_or_else(|e| {
        eprintln!("SENDER pairing failed: {e}");
        std::process::exit(1)
    });
    eprintln!(
        "SENDER paired with {} ({})",
        welcome["name"], welcome["model"]
    );
    c.send(json!({"t": "start", "mode": "mirror",
        "video": {"codec": "video/avc", "width": 320, "height": 240, "fps": 30},
        "audio": {"codec": "audio/opus", "rate": 48000, "channels": 2, "frame_ms": 5}}))
        .await;
    let ready = c.until("ready").await.unwrap_or_else(|e| {
        eprintln!("SENDER no ready: {e}");
        std::process::exit(1)
    });
    let mut video = testing::Media::new(&ready, "video_port", host).unwrap();
    let mut sound = testing::Media::new(&ready, "audio_port", host).unwrap();
    let packets = (seconds * 200) as usize;
    let tone = testing::opus_tone(packets, 5).expect("libopus");
    let t0 = Instant::now();
    let mut next_pic = 0usize;
    for (k, p) in tone.iter().enumerate() {
        let due = t0 + Duration::from_millis(5 * k as u64);
        if let Some(w) = due.checked_duration_since(Instant::now()) {
            tokio::time::sleep(w).await;
        }
        sound.audio(p, false, k as u32 * 5_000);
        // 30 fps; the file again and again (it starts with an IDR).
        while next_pic * 1000 / 30 <= k * 5 {
            let (au, idr) = &aus[next_pic % aus.len()];
            video.video(au, *idr, (next_pic as u64 * 1_000_000 / 30) as u32);
            next_pic += 1;
        }
    }
    c.send(json!({"t": "stop"})).await;
    c.send(json!({"t": "bye"})).await;
    eprintln!("SENDER sent {next_pic} pictures and {packets} sound packets");
}
