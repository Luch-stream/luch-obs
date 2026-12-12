//! The announcement (PROTOCOL.md 1a): `<name> · Luch` as `_luch._tcp` on the plain port, the TXT record saying the
//! TLS port, by a responder of our own (mdns-sd). Avahi over D-Bus is not reachable from OBS's Flatpak, nor on
//! Windows and macOS; a second responder beside Avahi shares port 5353 as mDNS allows.

use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::mpsc,
    time::Duration,
};

pub struct Announced {
    /// What it was announced on at the start (empty: no network yet, announced once there is one).
    pub on: Plan,
    stop: Option<mpsc::Sender<()>>,
    follow: Option<std::thread::JoinHandle<()>>,
}

pub const SERVICE: &str = "_luch._tcp.local.";

/// The instance name senders list.
pub fn instance(name: &str) -> String {
    format!("{name} \u{b7} Luch")
}

/// Where the receiver is announced (PROTOCOL.md 2, luch_recv::announce_plan): the interfaces the responder answers
/// on, and the addresses it gives, every one of which the receiver listens on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub ifaces: Vec<String>,
    pub addrs: Vec<IpAddr>,
}

/// The plan of `ifaces` for a receiver listening on `listen` (`0.0.0.0`: both families on every address), `only` the
/// interface chosen in the source's properties: never Docker's or a VM's bridge, a VPN only when it is the only
/// network, and only addresses it listens on.
pub fn plan(ifaces: &[luch_proto::addr::Iface], listen: Ipv4Addr, only: Option<&str>) -> Plan {
    let mut p = Plan::default();
    for (name, ip) in luch_recv::announce_plan(ifaces, listen, only) {
        if !p.ifaces.contains(&name) {
            p.ifaces.push(name);
        }
        p.addrs.push(ip);
    }
    p
}

/// The interfaces a person may choose in the source's properties: up, not loopback, with an address, never a
/// Docker's or a VM's bridge (luch_proto::addr::not_a_lan), the default route's first.
pub fn choices(ifaces: &[luch_proto::addr::Iface]) -> Vec<String> {
    let mut c: Vec<&luch_proto::addr::Iface> = ifaces
        .iter()
        .filter(|i| {
            i.up && !i.loopback && !i.addrs.is_empty() && !luch_proto::addr::not_a_lan(&i.name)
        })
        .collect();
    c.sort_by_key(|i| !i.default_route);
    c.into_iter().map(|i| i.name.clone()).collect()
}

/// `wlan0 (192.168.1.20, fe80::1)` for the log.
pub fn said(p: &Plan) -> String {
    let addrs: Vec<String> = p.addrs.iter().map(|a| a.to_string()).collect();
    format!("{} ({})", p.ifaces.join(", "), addrs.join(", "))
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

fn info(name: &str, port: u16, txt: &[String], p: &Plan) -> Result<ServiceInfo, String> {
    let host = format!("{}.local.", host_name());
    let props = properties(txt);
    ServiceInfo::new(
        SERVICE,
        &instance(name),
        &host,
        &p.addrs[..],
        port,
        &props[..],
    )
    .map_err(|e| e.to_string())
}

/// The plan with the interfaces' indexes: an interface made anew under its name (a dock's NIC plugged again) is
/// another, announced anew.
fn indexed(p: &Plan) -> (Plan, Vec<u32>) {
    let index = |n: &str| {
        std::ffi::CString::new(n)
            // SAFETY: a plain lookup by a valid C string.
            .map(|c| unsafe { libc::if_nametoindex(c.as_ptr()) })
            .unwrap_or(0)
    };
    (p.clone(), p.ifaces.iter().map(|n| index(n)).collect())
}

/// One responder for one plan: mdns-sd answers on the plan's interfaces alone (its own choice is every interface, and
/// on each the addresses of every other one in the same network to it: a bridge's fe80:: on Wi-Fi), with the plan's
/// addresses alone. A plan that changes gets a new one (a ServiceInfo registered again over a live one is announced
/// on one socket per family alone, and the interface selections only grow).
struct Live {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Live {
    fn start(name: &str, port: u16, txt: &[String], p: &Plan) -> Result<Live, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let up = (|| {
            daemon
                .disable_interface(IfKind::All)
                .map_err(|e| e.to_string())?;
            let names: Vec<IfKind> = p.ifaces.iter().map(|n| IfKind::Name(n.clone())).collect();
            daemon.enable_interface(names).map_err(|e| e.to_string())?;
            let i = info(name, port, txt, p)?;
            let fullname = i.get_fullname().to_string();
            daemon.register(i).map_err(|e| e.to_string())?;
            Ok::<_, String>(fullname)
        })();
        match up {
            Ok(fullname) => Ok(Live { daemon, fullname }),
            Err(e) => {
                let _ = daemon.shutdown();
                Err(e)
            }
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // A goodbye, so that senders drop it at once rather than when its record expires.
        if let Ok(rx) = self.daemon.unregister(&self.fullname) {
            let _ = rx.recv_timeout(Duration::from_secs(1));
        }
        let _ = self.daemon.shutdown();
    }
}

/// Announces the receiver on what `plan` gives for this computer's interfaces now, and anew within 15 s whenever that
/// changes: Wi-Fi joined after OBS started (with no network at the start, once there is one), a cable pulled, an
/// interface made anew. `log` says each change.
pub fn announce(
    name: &str,
    port: u16,
    txt: &[String],
    listen: Ipv4Addr,
    only: Option<String>,
    log: Box<dyn Fn(&str) + Send>,
) -> Result<Announced, String> {
    let now = move || plan(&luch_recv::interfaces(), listen, only.as_deref());
    let on = now();
    // The first one here, so that a responder that cannot start is said at once.
    let mut live = if on.addrs.is_empty() {
        None
    } else {
        Some(Live::start(name, port, txt, &on)?)
    };
    let mut was = live.as_ref().map(|_| indexed(&on));
    let (stop, stopped) = mpsc::channel::<()>();
    let (name, txt) = (name.to_string(), txt.to_vec());
    let follow = std::thread::Builder::new()
        .name("luch-obs-announce".into())
        .spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(Duration::from_secs(15))
            {
                let p = now();
                let key = (!p.addrs.is_empty()).then(|| indexed(&p));
                if key == was {
                    continue;
                }
                drop(live.take());
                was = None;
                if p.addrs.is_empty() {
                    log("not announced: no address on a network");
                    continue;
                }
                match Live::start(&name, port, &txt, &p) {
                    Ok(l) => {
                        log(&format!("announced on {}", said(&p)));
                        live = Some(l);
                        was = key;
                    }
                    // Tried again at the next turn (`was` stays None).
                    Err(e) => log(&format!("cannot announce on the network ({e})")),
                }
            }
            drop(live);
        })
        .map_err(|e| e.to_string())?;
    Ok(Announced {
        on,
        stop: Some(stop),
        follow: Some(follow),
    })
}

impl Drop for Announced {
    fn drop(&mut self) {
        // The thread ends at once and says goodbye on its way out.
        drop(self.stop.take());
        if let Some(f) = self.follow.take() {
            let _ = f.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, addrs: &[&str], default_route: bool) -> luch_proto::addr::Iface {
        luch_proto::addr::Iface {
            name: name.into(),
            addrs: addrs.iter().map(|a| a.parse().unwrap()).collect(),
            up: true,
            loopback: name == "lo",
            default_route,
        }
    }

    /// The field report's computer: Wi-Fi, Docker's bridges and a veth. Announced on Wi-Fi alone, its own addresses
    /// alone (mdns-sd's own choice gave every interface's, and a bridge's fe80:: on Wi-Fi: the same /64 to it).
    #[test]
    fn announced_on_wifi_alone_never_on_dockers_bridges() {
        let ifaces = [
            iface("lo", &["127.0.0.1", "::1"], false),
            iface(
                "wlan0",
                &["192.168.0.26", "fe80::649:ab55:1ba4:f7dc", "2001:db8::26"],
                true,
            ),
            iface("docker0", &["172.17.0.1", "fe80::42:acff:fe11:1"], false),
            iface(
                "br-3f2a9c",
                &["172.18.0.1", "fe80::1c78:19ff:fe7f:d6dd"],
                false,
            ),
            iface("veth12ab", &["fe80::9c3b:aff:fe00:1"], false),
        ];
        let p = plan(&ifaces, Ipv4Addr::UNSPECIFIED, None);
        assert_eq!(p.ifaces, ["wlan0"]);
        let addrs: Vec<String> = p.addrs.iter().map(|a| a.to_string()).collect();
        assert_eq!(
            addrs,
            ["192.168.0.26", "fe80::649:ab55:1ba4:f7dc", "2001:db8::26"]
        );
        // Listening on one IPv4 address: that one alone, no IPv6 (it would refuse).
        let p = plan(&ifaces, "192.168.0.26".parse().unwrap(), None);
        assert_eq!(p.ifaces, ["wlan0"]);
        assert_eq!(
            p.addrs,
            ["192.168.0.26".parse::<std::net::IpAddr>().unwrap()]
        );
        // The interface chosen in the source's properties.
        let two = [ifaces[1].clone(), iface("eth0", &["10.0.0.5"], false)];
        let p = plan(&two, Ipv4Addr::UNSPECIFIED, Some("eth0"));
        assert_eq!(p.ifaces, ["eth0"]);
        // One that is gone: as if none was chosen.
        let p = plan(&ifaces, Ipv4Addr::UNSPECIFIED, Some("eth9"));
        assert_eq!(p.ifaces, ["wlan0"]);
        // What the properties list to choose from: no loopback, no bridge.
        assert_eq!(choices(&two), ["wlan0", "eth0"]);
        assert_eq!(choices(&ifaces), ["wlan0"]);
    }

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
