//! Identity of the running transport, never a profile label or engine-reported name.
use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::LazyLock;

use super::super::{cloud::CloudProvider, gtp::LaunchSpec, ikatago};

pub(super) enum ImportSource {
    Direct,
    Zhizi,
    Remote(String),
    Unknown,
}

impl ImportSource {
    pub(super) fn from_launch(spec: &LaunchSpec) -> Self {
        let route = if let Some(cloud) = &spec.cloud {
            match cloud.provider {
                CloudProvider::Zhizi => return Self::Zhizi,
                CloudProvider::Custom => socket_route("Custom", cloud.url.trim(), cloud.url.trim()),
            }
        } else if let Some(ssh) = &spec.remote {
            let address = ssh.host.parse::<std::net::Ipv6Addr>()
                .map(|ip| format!("[{ip}]"))
                .or_else(|_| url::Host::parse(&ssh.host).map(|host| host.to_string()));
            address.ok().filter(|host| !host.is_empty()).filter(|_| !ssh.user.is_empty())
                .map(|host| remote("SSH", &format!("{host}:{}", ssh.port), (&ssh.user, &ssh.command)))
        } else if ikatago::is_ikatago_program(&spec.program) {
            let option = |name| {
                let mut values = spec.args.iter().enumerate().filter(|(_, word)| word.as_str() == name);
                let (at, _) = values.next()?;
                if values.next().is_some() { return None; }
                spec.args.get(at + 1).map(String::as_str).filter(|value| !value.is_empty() && !value.starts_with("--"))
            };
            if option("--password").is_none() { return Self::Unknown; }
            match (option("--platform"), option("--username")) {
                (Some("colab"), Some(account)) => Some(remote("iKataGo", "Colab", account)),
                (Some("all"), Some(account)) => Some(remote("iKataGo", "Other platform", account)),
                _ => None,
            }
        } else {
            return Self::Direct;
        };
        route.map_or(Self::Unknown, Self::Remote)
    }
}

/// Display only the endpoint's authority, never its path, credentials, query or fragment.
pub(in crate::engine) fn socket_route(service: &str, url: &str, account: impl Hash) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    if !matches!(url.scheme(), "ws" | "wss") { return None; }
    Some(remote(service, &format!("{}:{}", url.host()?, url.port_or_known_default()?), account))
}

fn remote(service: &str, authority: &str, account: impl Hash) -> String {
    // Process-scoped pseudonym distinguishes accounts/endpoints without exposing the raw ID or
    // embedding a stable fingerprint of credentials into UI state or persisted settings.
    static SALT: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    let tag = SALT.hash_one((service, authority, account));
    format!("{service} · {authority} · #{tag:016x}")
}
