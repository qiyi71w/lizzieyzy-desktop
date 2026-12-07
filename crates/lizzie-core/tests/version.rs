//! The version users see (`next-YYYY-MM-DD.N`) for the program's SemVer `YYMM.D.N`, as Java B2
//! `scripts/macos_bundle_version.py` maps a release name to its bundle version, and the `AP` value
//! of saved records.
use lizzie_core::version::{display_version, record_application};
use semver::Version;

fn display(version: &str) -> String {
    display_version(&Version::parse(version).unwrap())
}

#[test]
fn release_dates_show_as_their_release_name() {
    for (version, name) in [
        ("2601.5.1", "next-2026-01-05.1"),
        ("2612.20.1", "next-2026-12-20.1"),
        ("2612.31.1", "next-2026-12-31.1"),
        ("2612.31.12", "next-2026-12-31.12"),
        ("2802.29.3", "next-2028-02-29.3"),
    ] {
        assert_eq!(display(version), name, "{version}");
    }
}

#[test]
fn other_versions_show_as_they_are() {
    for version in [
        "0.1.0",
        "0.2.0",
        "1.0.0",
        "2612.20.1-beta.1",
        "2612.20.1+dev",
        "2613.1.1",
        "2600.1.1",
        "2602.30.1",
        "2702.29.1",
        "2601.0.1",
        "2601.5.0",
        "2601.5.100",
        "12345.1.1",
    ] {
        assert_eq!(display(version), version);
    }
}

#[test]
fn saved_records_name_the_program_with_its_display_version() {
    assert_eq!(
        record_application(&Version::new(2612, 20, 1)),
        "LizzieYzy Next: next-2026-12-20.1"
    );
    assert_eq!(record_application(&Version::new(0, 1, 0)), "LizzieYzy Next: 0.1.0");
}
