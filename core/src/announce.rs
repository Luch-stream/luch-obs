//! The announcement (PROTOCOL.md 1a): `<name> · Luch` as `_luch._tcp` on the plain port, the TXT record saying the
//! TLS port, by a responder of our own (mdns-sd). Avahi over D-Bus is not reachable from OBS's Flatpak, nor on
//! Windows and macOS; a second responder beside Avahi shares port 5353 as mDNS allows.

use mdns_sd::{ServiceDaemon, ServiceInfo};

pub struct Announced {
    daemon: ServiceDaemon,
    fullname: String,
}

pub const SERVICE: &str = "_luch._tcp.local.";

/// The instance name senders list.
pub fn instance(name: &str) -> String {
    format!("{name} \u{b7} Luch")
}

fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: a buffer of the length said; gethostname NUL-terminates within it or fails.
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
    let name = if ok {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).into_owned()
    } else {
        String::new()
    };
    let name: String = name
        .split('.')
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if name.is_empty() {
        "obs".into()
    } else {
        name
    }
}

/// The TXT record's `key=value` strings as mdns-sd's properties.
pub fn properties(txt: &[String]) -> Vec<(String, String)> {
    txt.iter()
        .map(|e| match e.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (e.clone(), String::new()),
        })
        .collect()
}

pub fn announce(name: &str, port: u16, txt: &[String]) -> Result<Announced, String> {
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let host = format!("{}.local.", host_name());
    let props = properties(txt);
    let info = ServiceInfo::new(SERVICE, &instance(name), &host, "", port, &props[..])
        .map_err(|e| e.to_string())?
        .enable_addr_auto();
    let fullname = info.get_fullname().to_string();
    daemon.register(info).map_err(|e| e.to_string())?;
    Ok(Announced { daemon, fullname })
}

impl Drop for Announced {
    fn drop(&mut self) {
        // A goodbye, so that senders drop it at once rather than when its record expires.
        if let Ok(rx) = self.daemon.unregister(&self.fullname) {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
        }
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_txt_record_goes_out_as_keys_and_values() {
        let txt = luch_recv::txt_of(
            "OBS",
            "abc",
            "OBS: Desk",
            &["video/avc", "video/av01"],
            47802,
        );
        assert_eq!(
            properties(&txt),
            vec![
                ("v".into(), "0".into()),
                ("id".into(), "abc".into()),
                ("name".into(), "OBS: Desk".into()),
                ("model".into(), "OBS".into()),
                ("dec".into(), "avc,av1".into()),
                ("tls".into(), "47802".into()),
            ]
        );
        assert_eq!(instance("OBS: Desk"), "OBS: Desk \u{b7} Luch");
        assert!(!host_name().contains('.'));
    }
}
