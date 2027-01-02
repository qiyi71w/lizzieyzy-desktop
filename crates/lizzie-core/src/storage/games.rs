//! Copying the automatically saved games into another 引擎与棋谱文件夹 (选用已有文件夹).
//!
//! Every file below `games/` goes to the same place in the other folder. One that is there already
//! with the same content is that game; with another content, both stay and the copy gets a free name
//! (`<name> (2).sgf`). A copy is written under a name of its own, compared with its source and on
//! disk before it gets its name, so a stopped one never looks like a game. The source is only read.
//! A copy that was saved over since is the user's, and stays when the copies are taken back.

use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::migration::{Files, Kind};
use super::moving::{state, Ended};
use super::place::{make_dir, unmake, Made};

/// The games' places in the other folder.
#[derive(Debug, Default)]
pub struct Copied {
    /// Where each file of the source is now.
    pub places: HashMap<PathBuf, PathBuf>,
    /// The files and folders this copy made.
    pub made: Vec<Made>,
}

#[derive(Debug)]
pub enum CopyEnd {
    Cancelled,
    /// At the file or folder `path`.
    Failed { path: PathBuf, error: io::Error },
}

/// The links below `games` and, where the copy of `games` would follow them, below `into`, which
/// the user is asked to see to first.
pub fn links(games: &Path, into: &Path, files: &dyn Files) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(relative) = dirs.pop() {
        for at in [into, games] {
            let dir = at.join(&relative);
            match files.kind(&dir)? {
                Some(Kind::Link) => found.push(dir),
                Some(Kind::Dir) if at == games => {
                    for (name, kind) in files.list(&dir)? {
                        match kind {
                            Kind::Link => found.push(dir.join(name)),
                            Kind::Dir => dirs.push(relative.join(name)),
                            Kind::File => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The number of files below `games`, and the space the copies [`copy`] would make of them in
/// `into` take.
pub fn measure(games: &Path, into: &Path, files: &dyn Files) -> io::Result<(u64, u64)> {
    let all = list(games, files)?;
    let mut needed = 0;
    for relative in &all {
        let content = files.digest(&games.join(relative))?;
        if !place_for(&into.join(relative), content, files)?.1 {
            needed += content.0;
        }
    }
    Ok((all.len() as u64, needed))
}

/// Where the game `content` goes that is to be at `to`, and whether it is there already.
fn place_for(to: &Path, content: (u64, [u8; 32]), files: &dyn Files) -> io::Result<(PathBuf, bool)> {
    let mut target = to.to_path_buf();
    let mut number = 1;
    while let Some(kind) = files.kind(&target)? {
        if kind == Kind::File && files.digest(&target)? == content {
            return Ok((target, true));
        }
        number += 1;
        let stem = to.file_stem().unwrap_or_default().to_string_lossy();
        let extension = to.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        target = to.with_file_name(format!("{stem} ({number}){extension}"));
    }
    Ok((target, false))
}

/// The files below `dir`, relative to it.
fn list(dir: &Path, files: &dyn Files) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(relative) = dirs.pop() {
        let entries = match files.list(&dir.join(&relative)) {
            Err(e) if e.kind() == ErrorKind::NotFound && relative.as_os_str().is_empty() => return Ok(found),
            entries => entries?,
        };
        for (name, kind) in entries {
            match kind {
                Kind::Dir => dirs.push(relative.join(name)),
                Kind::File => found.push(relative.join(name)),
                Kind::Link => {}
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Copies the files below `games` to `into`. `go_on` is asked before each one, with the number done
/// and the number of all. However it ends, [`Copied::made`] names what was made; on an end before
/// the last file nothing of it is left, except what the returned [`Ended`] names.
pub fn copy(
    games: &Path,
    into: &Path,
    files: &dyn Files,
    go_on: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Copied, (CopyEnd, Ended)> {
    let mut copied = Copied::default();
    match copy_all(games, into, files, go_on, &mut copied) {
        Ok(()) => Ok(copied),
        Err(end) => Err((end, unmake(&copied.made, files))),
    }
}

fn copy_all(
    games: &Path,
    into: &Path,
    files: &dyn Files,
    go_on: &mut dyn FnMut(u64, u64) -> bool,
    copied: &mut Copied,
) -> Result<(), CopyEnd> {
    let failed = |path: &Path, error| CopyEnd::Failed { path: path.to_path_buf(), error };
    let all = list(games, files).map_err(|e| failed(games, e))?;
    for (done, relative) in all.iter().enumerate() {
        if !go_on(done as u64, all.len() as u64) {
            return Err(CopyEnd::Cancelled);
        }
        let from = games.join(relative);
        let to = copy_one(&from, &into.join(relative), files, &mut copied.made).map_err(|e| failed(&from, e))?;
        copied.places.insert(from, to);
    }
    Ok(())
}

fn copy_one(from: &Path, to: &Path, files: &dyn Files, made: &mut Vec<Made>) -> io::Result<PathBuf> {
    let content = files.digest(from)?;
    let Some(dir) = to.parent() else { return Err(ErrorKind::InvalidInput.into()) };
    make_dir(dir, files, made)?;
    let (target, there) = place_for(to, content, files)?;
    if there {
        return Ok(target);
    }
    let mut unfinished = target.clone().into_os_string();
    unfinished.push(format!(".copying-{}", std::process::id()));
    let unfinished = PathBuf::from(unfinished);
    if files.kind(&unfinished)?.is_some() {
        return Err(io::Error::new(ErrorKind::AlreadyExists, unfinished.to_string_lossy()));
    }
    made.push(Made { path: unfinished.clone(), state: None });
    files.copy(from, &unfinished)?;
    files.sync(&unfinished)?;
    if files.digest(&unfinished)? != content {
        return Err(io::Error::new(ErrorKind::InvalidData, "the copy differs from the game"));
    }
    let copy = state(&unfinished)?;
    // Another game may have come to that name meanwhile.
    files.rename_new(&unfinished, &target)?;
    made.pop();
    made.push(Made { path: target.clone(), state: copy });
    files.sync(dir)?;
    Ok(target)
}
