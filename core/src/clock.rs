//! OBS's clock: os_gettime_ns() is CLOCK_MONOTONIC on Linux, which is also what `Instant` reads there.

use std::{sync::OnceLock, time::Instant};

pub fn now_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid timespec to fill.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

/// `at` on OBS's clock, in ns: from one reading of both clocks, so that instants 5 ms apart are 5 ms apart here.
pub fn ns_of(at: Instant) -> u64 {
    static BASE: OnceLock<(Instant, u64)> = OnceLock::new();
    let &(i0, n0) = BASE.get_or_init(|| (Instant::now(), now_ns()));
    if at >= i0 {
        n0 + (at - i0).as_nanos() as u64
    } else {
        n0.saturating_sub((i0 - at).as_nanos() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_instant_lands_on_obss_clock() {
        let a = Instant::now();
        let n = now_ns();
        let back = ns_of(a);
        assert!(
            n.abs_diff(back) < 1_000_000,
            "within a ms: {}",
            n.abs_diff(back)
        );
        assert_eq!(
            ns_of(a + Duration::from_millis(5)),
            back + 5_000_000,
            "exactly"
        );
    }
}
