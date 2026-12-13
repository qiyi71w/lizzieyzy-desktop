//! On-demand network and proxy environment fingerprinting for download route caching and cooldowns.
//!
//! Reads the active non-loopback network interfaces and (when `ProxyMode::System` is selected) the
//! resolved system proxy endpoint synchronously when a download or speed test starts or finishes —
//! with no background polling thread, no OS notification daemon, and no credentials or raw IP
//! addresses stored in the resulting fingerprint.
use lizzie_core::{
    resources as r,
    settings::{NetworkSettings, ProxyMode},
};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Captures the current network and proxy environment for route-cache scoping.
pub fn capture(settings: &NetworkSettings) -> r::NetworkEnvironment {
    let proxy = r::ProxyFingerprint::from_settings(settings);
    let system_proxy = if settings.proxy_mode == ProxyMode::System {
        resolve_system_proxy()
    } else {
        None
    };
    let network_id = fingerprint_from_interfaces(&active_interfaces());
    r::NetworkEnvironment {
        proxy,
        system_proxy,
        network_id,
    }
}

/// Safe `scheme://host[:port]` representation of a proxy URI, strictly stripping any credentials,
/// path, or query string.
fn format_safe_proxy_uri(uri: &http::Uri) -> Option<String> {
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let host = uri.host()?.to_ascii_lowercase();
    let port = uri.port_u16().unwrap_or(match scheme.as_str() {
        "https" => 443,
        "socks5" | "socks5h" | "socks4" => 1080,
        _ => 80,
    });
    Some(format!("{scheme}://{host}:{port}"))
}

fn resolve_system_proxy() -> Option<String> {
    let matcher = hyper_util::client::proxy::matcher::Matcher::from_system();
    let lookup = |raw: &str| -> Option<String> {
        let uri: http::Uri = raw.parse().ok()?;
        let intercept = matcher.intercept(&uri)?;
        format_safe_proxy_uri(intercept.uri())
    };
    let https = lookup("https://github.com:443/");
    let http = lookup("http://github.com:80/");
    match (https, http) {
        (None, None) => None,
        (https, http) => Some(format!(
            "https={};http={}",
            https.as_deref().unwrap_or("-"),
            http.as_deref().unwrap_or("-")
        )),
    }
}

/// Hashes the canonical sorted set of active non-loopback interface addresses into an opaque
/// SHA-256 digest so raw local IP addresses and interface names are never logged or persisted.
pub(crate) fn fingerprint_from_interfaces(entries: &[(String, IpAddr)]) -> String {
    let mut normalized: Vec<(String, IpAddr)> = entries
        .iter()
        .filter(|(_, ip)| !ip.is_loopback() && !ip.is_unspecified())
        .cloned()
        .collect();
    if normalized.is_empty() {
        return String::new();
    }
    normalized.sort();
    normalized.dedup();
    let mut hasher = Sha256::new();
    for (name, ip) in &normalized {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(ip.to_string().as_bytes());
        hasher.update([b'\n']);
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(unix)]
fn active_interfaces() -> Vec<(String, IpAddr)> {
    use std::ffi::CStr;
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` allocates a linked list valid until `freeifaddrs`; every pointer is
    // checked for null before dereferencing.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut entry = list;
        while let Some(e) = entry.as_ref() {
            entry = e.ifa_next;
            let flags = e.ifa_flags as libc::c_int;
            if flags & libc::IFF_UP == 0 || flags & libc::IFF_LOOPBACK != 0 {
                continue;
            }
            let Some(addr) = e.ifa_addr.as_ref() else { continue };
            let ip = match i32::from(addr.sa_family) {
                libc::AF_INET => {
                    let v4 = &*(e.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let v6 = &*(e.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            let name = if e.ifa_name.is_null() {
                String::new()
            } else {
                CStr::from_ptr(e.ifa_name).to_string_lossy().into_owned()
            };
            out.push((name, ip));
        }
        libc::freeifaddrs(list);
        out
    }
}

#[cfg(windows)]
fn active_interfaces() -> Vec<(String, IpAddr)> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 32 * 1024u32;
    for _ in 0..3 {
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buffer` holds `size` bytes aligned for `IP_ADAPTER_ADDRESSES_LH` and lives
        // throughout traversal.
        let status = unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC.0), flags, None, Some(first), &mut size) };
        if status == 111 {
            continue;
        }
        if status != 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut adapter = first.cast_const();
        // SAFETY: pointers come from `GetAdaptersAddresses` inside `buffer` and are null-checked.
        unsafe {
            while let Some(a) = adapter.as_ref() {
                adapter = a.Next;
                if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                let name = a.AdapterName.to_string().unwrap_or_default();
                let mut unicast = a.FirstUnicastAddress.cast_const();
                while let Some(u) = unicast.as_ref() {
                    unicast = u.Next;
                    let Some(addr) = u.Address.lpSockaddr.as_ref() else {
                        continue;
                    };
                    let ip = if addr.sa_family == AF_INET {
                        let v4 = &*(u.Address.lpSockaddr as *const SOCKADDR_IN);
                        IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.S_un.S_addr)))
                    } else if addr.sa_family == AF_INET6 {
                        let v6 = &*(u.Address.lpSockaddr as *const SOCKADDR_IN6);
                        IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte))
                    } else {
                        continue;
                    };
                    out.push((name.clone(), ip));
                }
            }
        }
        return out;
    }
    Vec::new()
}

#[cfg(not(any(unix, windows)))]
fn active_interfaces() -> Vec<(String, IpAddr)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_order_independent_and_changes_on_interface_switch() {
        let a = fingerprint_from_interfaces(&[
            ("wlan0".into(), IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))),
            ("lo".into(), IpAddr::V4(Ipv4Addr::LOCALHOST)),
        ]);
        let b = fingerprint_from_interfaces(&[
            ("wlan0".into(), IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))),
        ]);
        assert_eq!(a, b, "loopback addresses must not affect fingerprint");
        assert_eq!(a.len(), 64, "fingerprint is an opaque sha256 hex digest");
        assert!(!a.contains("192.168.1.10"));

        let c = fingerprint_from_interfaces(&[
            ("wlan0".into(), IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))),
            ("wg0".into(), IpAddr::V4(Ipv4Addr::new(10, 66, 0, 2))),
        ]);
        let c_reordered = fingerprint_from_interfaces(&[
            ("wg0".into(), IpAddr::V4(Ipv4Addr::new(10, 66, 0, 2))),
            ("wlan0".into(), IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))),
        ]);
        assert_eq!(c, c_reordered);
        assert_ne!(a, c, "adding VPN interface must change network fingerprint");
    }

    #[test]
    fn safe_proxy_uri_strips_credentials_and_query() {
        let uri: http::Uri = "http://secretuser:secretpass@proxy.example.com:8080/path?token=abc"
            .parse()
            .unwrap();
        let safe = format_safe_proxy_uri(&uri).unwrap();
        assert_eq!(safe, "http://proxy.example.com:8080");
        assert!(!safe.contains("secret"));
        assert!(!safe.contains("token"));
    }

    #[test]
    fn direct_and_manual_capture_omit_system_proxy() {
        let direct = capture(&NetworkSettings {
            proxy_mode: ProxyMode::Direct,
            proxy_host: "127.0.0.1".into(),
            proxy_port: 8888,
        });
        assert_eq!(direct.proxy, r::ProxyFingerprint::Direct);
        assert_eq!(direct.system_proxy, None);

        let manual = capture(&NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_host: "127.0.0.1".into(),
            proxy_port: 8888,
        });
        assert_eq!(
            manual.proxy,
            r::ProxyFingerprint::Manual {
                host: "127.0.0.1".into(),
                port: 8888
            }
        );
        assert_eq!(manual.system_proxy, None);
        assert_ne!(direct, manual);
    }
}
