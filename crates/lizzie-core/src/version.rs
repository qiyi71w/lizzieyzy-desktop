//! The program's version as users see it. The program and its packages carry the SemVer `YYMM.D.N`
//! (Java B2 `scripts/macos_bundle_version.py`: two-digit year and month, the day without a leading
//! zero, the release's number on that day); users see the release name `next-YYYY-MM-DD.N` that
//! LizzieYzy Next (Java) uses. Update checks compare the SemVer.

use semver::Version;

/// `YYMM.D.N` as `next-YYYY-MM-DD.N` (`2612.20.1` → `next-2026-12-20.1`). A version that is not a
/// release date in that form (`0.1.0`, a development build with a pre-release or build part, a
/// month or day that does not exist, a number outside 1–99) is shown as it is.
pub fn display_version(version: &Version) -> String {
    let (major, day, serial) = (version.major, version.minor, version.patch);
    let (year, month) = (2000 + major / 100, major % 100);
    let release = version.pre.is_empty()
        && version.build.is_empty()
        && (101..=9912).contains(&major)
        && (1..=99).contains(&serial)
        && u32::try_from(day).is_ok_and(|d| chrono::NaiveDate::from_ymd_opt(year as i32, month as u32, d).is_some());
    if release {
        format!("next-{year}-{month:02}-{day:02}.{serial}")
    } else {
        version.to_string()
    }
}

/// The `AP` value of records this program saves: the product and its display version, as Java
/// `SGFParser` writes `AP[LizzieYzy Next: <nextVersion>]`.
pub fn record_application(version: &Version) -> String {
    format!("LizzieYzy Next: {}", display_version(version))
}
