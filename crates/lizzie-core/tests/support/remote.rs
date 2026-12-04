//! Remote (SSH) engine profiles for tests whose launcher accepts the launch and reports later, as
//! the SSH connector does.

use lizzie_core::engine::profile::EngineProfile;
use lizzie_core::engine::ssh::SshSettings;

pub fn ssh(host: &str) -> SshSettings {
    SshSettings {
        host: host.into(),
        port: "2222".into(),
        user: "go".into(),
        ..SshSettings::default()
    }
}

pub fn remote(name: &str, host: &str) -> EngineProfile {
    EngineProfile {
        name: name.into(),
        command: "~/katago/katago gtp -model ~/m.bin.gz".into(),
        ssh: Some(ssh(host)),
        ..EngineProfile::default()
    }
}
