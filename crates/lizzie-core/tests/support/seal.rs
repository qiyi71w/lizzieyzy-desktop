use lizzie_core::diagnostics::Diagnostics;

/// After close, a successful flush means all segments and the run guard have been closed.
pub fn journal(diagnostics: &Diagnostics) {
    diagnostics.close();
    assert!(diagnostics.flush());
}
