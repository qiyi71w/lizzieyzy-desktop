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
use std::net::IpAddr;

use crate::interfaces::{addresses, Families, InterfaceAddress};

/// Captures the current network and proxy environment for route-cache scoping.
pub fn capture(settings: &NetworkSettings) -> r::NetworkEnvironment {
    let proxy = r::ProxyFingerprint::from_settings(settings);
    let system_proxy = if settings.proxy_mode == ProxyMode::System {
        resolve_system_proxy()
    } else {
        None
    };
    let network_id = fingerprint_from_interfaces(&addresses(Families::All));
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
fn fingerprint_from_interfaces(entries: &[InterfaceAddress]) -> String {
    let mut normalized: Vec<(&str, IpAddr)> = entries
        .iter()
        .filter(|a| a.up && !a.loopback && !a.ip.is_loopback() && !a.ip.is_unspecified())
        .map(|a| (a.name.as_str(), a.ip))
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

#[cfg(test)]
mod tests {
    use super::*;
    fn addr(name: &str, ip: &str) -> InterfaceAddress {
        InterfaceAddress {
            name: name.into(),
            up: true,
            loopback: false,
            ip: ip.parse().unwrap(),
        }
    }

    #[test]
    fn fingerprint_is_order_independent_and_changes_on_interface_switch() {
        let wlan = || addr("wlan0", "192.168.1.10");
        let vpn = || addr("wg0", "2001:db8::1");
        let a = fingerprint_from_interfaces(&[
            wlan(),
            wlan(),
            addr("lo", "127.0.0.1"),
            addr("eth0", "::"),
            InterfaceAddress { up: false, ..vpn() },
            InterfaceAddress {
                loopback: true,
                ..vpn()
            },
        ]);
        let b = fingerprint_from_interfaces(&[wlan()]);
        assert_eq!(a, b, "loopback addresses must not affect fingerprint");
        assert_eq!(a.len(), 64, "fingerprint is an opaque sha256 hex digest");
        assert!(!a.contains("192.168.1.10"));

        let c = fingerprint_from_interfaces(&[wlan(), vpn()]);
        let c_reordered = fingerprint_from_interfaces(&[vpn(), wlan()]);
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
        assert!(matches!(manual.proxy, r::ProxyFingerprint::Manual(_)));
        assert_eq!(manual.system_proxy, None);
        assert_ne!(direct, manual);
    }
}
