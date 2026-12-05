//! 开局库 in the workbench: importing and deleting libraries (综合设置 > 对局与操作 > 开局库), the
//! library a 人机对弈 or 引擎对战 on the open record may start from, and setting up a game's board
//! from one of its openings.

use std::sync::Arc;

use super::Workbench;
use crate::api::{ApiError, CommandResult, ErrorKind, OpeningLibraryCommand, OpeningLibraryView};
use crate::openings::{self, ImportError, Opening, OpeningLibrary, BUILTIN_ID};
use crate::record::DocumentEdit;

/// 删除 of the built-in library.
const BUILTIN_UNDELETABLE: &str = "product.openingLibraryBuiltin";
/// A game asked for a library that is no longer there (deleted meanwhile).
const LIBRARY_MISSING: &str = "product.openingLibraryMissing";
/// A game asked for a library whose 五子棋规则 is not the record's.
const LIBRARY_RULE_MISMATCH: &str = "product.openingLibraryRuleMismatch";

fn refused(key: &str) -> CommandResult {
    CommandResult::Refused { message_key: key.into() }
}

impl Workbench {
    pub fn opening_library(&mut self, op: OpeningLibraryCommand) -> Result<CommandResult, ApiError> {
        let mut next = self.opening_libraries.clone();
        match op {
            OpeningLibraryCommand::Import { file_name, bytes, rule } => {
                let (rule, list) = match openings::read(&file_name, &bytes, rule) {
                    Ok(read) => read,
                    Err(ImportError::NeedsRule) => return Ok(CommandResult::OpeningLibraryNeedsRule),
                    Err(ImportError::Rejected(problem)) => {
                        return Ok(CommandResult::OpeningLibraryRejected { problem })
                    }
                };
                let n = next
                    .iter()
                    .filter_map(|l| l.id.strip_prefix("imported-")?.parse::<u64>().ok())
                    .max()
                    .unwrap_or(0)
                    + 1;
                let name = std::path::Path::new(&file_name)
                    .file_stem()
                    .map_or_else(|| file_name.clone(), |s| s.to_string_lossy().into_owned());
                next.push(Arc::new(OpeningLibrary {
                    id: format!("imported-{n}"),
                    name,
                    rule,
                    file: Some(file_name),
                    openings: list,
                }));
            }
            OpeningLibraryCommand::Delete { id } => {
                if id == BUILTIN_ID {
                    return Ok(refused(BUILTIN_UNDELETABLE));
                }
                let Some(at) = next.iter().position(|l| l.id == id) else {
                    return Ok(CommandResult::Unchanged);
                };
                next.remove(at);
            }
        }
        openings::save(&self.storage.opening_libraries_file(), &next)
            .map_err(|e| ApiError::new(ErrorKind::Io, e.to_string()))?;
        self.opening_libraries = next;
        Ok(CommandResult::Done)
    }

    pub(super) fn opening_libraries_view(&self) -> Vec<OpeningLibraryView> {
        std::iter::once(openings::builtin())
            .chain(self.opening_libraries.iter().cloned())
            .map(|l| OpeningLibraryView {
                id: l.id.clone(),
                name: l.name.clone(),
                rule: l.rule,
                count: l.openings.len() as u32,
                builtin: l.file.is_none(),
                file: l.file.clone(),
            })
            .collect()
    }

    /// The library `id` a game on the open record starts from, or why it cannot: the library is
    /// gone, or its 五子棋规则 is not the record's.
    pub(super) fn opening_library_for(&self, id: &str) -> Result<Arc<OpeningLibrary>, CommandResult> {
        let library = std::iter::once(openings::builtin())
            .chain(self.opening_libraries.iter().cloned())
            .find(|l| l.id == id)
            .ok_or_else(|| refused(LIBRARY_MISSING))?;
        let rec = &self.doc.record;
        if !library.fits(rec.game_type(), rec.gomoku_rule()) {
            return Err(refused(LIBRARY_RULE_MISMATCH));
        }
        Ok(library)
    }

    /// A new empty record of the open record's 棋类 and rule on the opening's board replaces the
    /// open one, with the opening's moves played; the cursor is on the last.
    pub(super) fn play_opening(&mut self, opening: &Opening, engine_game: bool) {
        self.reopen_empty_board(opening.board(), engine_game);
        for (n, &point) in opening.moves.iter().enumerate() {
            let edit = DocumentEdit::Play {
                at: self.cursor,
                color: Opening::color(n),
                point,
                alternate: false,
                rules: self.play_rules(),
            };
            if let Some(node) = self.apply_edit(edit).ok().and_then(|a| a.node) {
                self.cursor = node;
            }
        }
    }
}
