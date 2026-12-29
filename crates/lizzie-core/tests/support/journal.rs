use lizzie_core::diagnostics::journal::{read, Channel, Event};
use lizzie_core::workbench::Workbench;

pub fn daily(wb: &Workbench) -> Vec<Event> {
    assert!(wb.diagnostics().flush());
    read(&wb.storage().logs_dir, Channel::Daily).unwrap()
        .flat_map(|s| s.unwrap().records).map(|row| row.event).collect()
}
