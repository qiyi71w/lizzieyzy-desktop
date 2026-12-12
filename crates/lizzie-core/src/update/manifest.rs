use super::{Release, ReleaseAsset};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// Match tools/update-manifest.mjs. Tauri signs this marker in the trusted comment's version
// field. Package signatures instead carry a SemVer, so neither verifier accepts the other use.
const MANIFEST_PURPOSE: &str = "lizzieyzy-update-manifest-v1";
const MAX_SEQUENCE: u64 = (1 << 53) - 1;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
struct Payload {
    version: String,
    prerelease: bool,
    sequence: u64,
    #[serde(rename = "notesUrl")]
    notes_url: Option<String>,
    pub_date: Option<String>,
    platforms: BTreeMap<String, ReleaseAsset>,
}

pub(super) struct ManifestKey(PublicKey);

impl ManifestKey {
    pub(super) fn new(pubkey: &str) -> Result<Self, String> {
        let text = decode(pubkey)?;
        PublicKey::decode(&text).map(Self).map_err(|e| e.to_string())
    }

    pub(super) fn open(&self, text: &str) -> Result<Release, String> {
        let Envelope { payload, signature } = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let sig = decode_signature(&signature).map_err(|_| "malformed manifest signature")?;
        self.0.verify(payload.as_bytes(), &sig, false).map_err(|_| "manifest signature did not verify")?;
        let mut signed_versions = sig.trusted_comment().split('\t').filter_map(|field| field.strip_prefix("version:"));
        if signed_versions.next() != Some(MANIFEST_PURPOSE) || signed_versions.next().is_some() {
            return Err("signature is not for an update manifest".into());
        }
        // Interpret the payload only after authentication. In particular, no untrusted version
        // or address goes into the result, the updater or the release link.
        let digest = format!("{:x}", Sha256::digest(payload.as_bytes()));
        let payload: Payload = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
        payload.validate(digest)
    }
}

impl Payload {
    fn validate(self, digest: String) -> Result<Release, String> {
        let version = self.version.parse::<semver::Version>().map_err(|e| e.to_string())?;
        if !(1..=MAX_SEQUENCE).contains(&self.sequence) {
            return Err("invalid release sequence".into());
        }
        if self.notes_url.as_deref().is_some_and(|url| !web_url(url)) {
            return Err("notesUrl is not a web address".into());
        }
        if self.pub_date.as_deref().is_some_and(|date| chrono::DateTime::parse_from_rfc3339(date).is_err()) {
            return Err("pub_date is not an RFC 3339 date".into());
        }
        if self.platforms.is_empty() {
            return Err("the manifest has no platforms".into());
        }
        for (key, asset) in &self.platforms {
            if !web_url(&asset.url) || asset.mirrors.iter().any(|url| !web_url(url)) {
                return Err(format!("{key} has an invalid download address"));
            }
            if decode_signature(&asset.signature).is_err() {
                return Err(format!("{key} has no usable package signature"));
            }
            if !(1..=MAX_SEQUENCE).contains(&asset.size) {
                return Err(format!("{key} has an invalid size"));
            }
        }
        Ok(Release {
            version,
            prerelease: self.prerelease,
            sequence: self.sequence,
            notes_url: self.notes_url,
            platforms: self.platforms,
            digest,
        })
    }
}

fn decode_signature(encoded: &str) -> Result<Signature, String> {
    Signature::decode(&decode(encoded)?).map_err(|e| e.to_string())
}

fn decode(encoded: &str) -> Result<String, String> {
    let bytes = STANDARD.decode(encoded).map_err(|_| "invalid base64 in update signing material")?;
    String::from_utf8(bytes).map_err(|_| "invalid UTF-8 in update signing material".into())
}

fn web_url(value: &str) -> bool {
    (value.starts_with("https://") || value.starts_with("http://"))
        && !value.contains(char::is_whitespace)
        && url::Url::parse(value).is_ok_and(|u| u.has_host() && u.username().is_empty() && u.password().is_none())
}
