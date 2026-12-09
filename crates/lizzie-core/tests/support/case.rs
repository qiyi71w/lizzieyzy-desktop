//! Whether a test folder can hold two names that differ only in case.

use std::path::Path;

/// Whether `dir` (an existing folder) tells names apart by case: Linux file systems do; NTFS and
/// APFS as normally set up do not, and a fixture with two such names in one folder cannot be made
/// there. Probed with a file that is removed again. On Linux the answer must be yes, so that the
/// fixtures it guards never go untested there.
pub fn tells_case_apart(dir: &Path) -> bool {
    let (lower, upper) = (dir.join("case-probe"), dir.join("CASE-PROBE"));
    std::fs::write(&lower, b"lower").unwrap();
    let apart = !upper.exists();
    std::fs::remove_file(&lower).unwrap();
    assert!(apart || !cfg!(target_os = "linux"), "{} does not tell case apart", dir.display());
    apart
}
