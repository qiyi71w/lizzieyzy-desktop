//! What keeps the location of the 引擎与棋谱文件夹 from being changed.

use lizzie_core::api::{FolderChoice, FolderRefusal, FolderTask};
use lizzie_core::workbench::Workbench;

/// The tasks to end before the location can be changed.
pub fn in_the_way(wb: &mut Workbench) -> Vec<FolderTask> {
    match wb.begin_folder_plan(FolderChoice::Default) {
        Ok(_) => Vec::new(),
        Err(FolderRefusal::Busy { tasks }) => tasks,
        Err(other) => panic!("{other:?}"),
    }
}
