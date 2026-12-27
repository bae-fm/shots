//! `builds-next shots designs` writes the repo's boards as pages that a browser opens from
//! a file or from a server of files, with no Chrome (README, "Pages of the
//! designs"): the page of all designs of origin/main (all.rs), the page of the
//! boards whose names start with a prefix, beside those of origin/main
//! (few.rs), and the view of one board of this checkout (scratch.rs).

mod all;
mod board;
mod canvas;
mod colors;
mod few;
mod headings;
mod scratch;
mod swap;
mod system;
#[cfg(test)]
#[path = "designs_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};

use boards::{BOARD_SUFFIX, Folders, Git, MOCKS, Source};
use url::Url;

use crate::cli::DesignsArgs;

/// The revision the pages show as main's.
const MAIN: &str = "origin/main";

type Result<T> = std::result::Result<T, String>;

/// What the checker reads the boards with.
#[derive(Clone, Copy)]
pub(crate) struct Repo<'a> {
    pub(crate) git: &'a Git,
    /// The top of the checkout the command runs in.
    pub(crate) root: &'a Path,
    pub(crate) folders: &'a Folders,
}

impl<'a> Repo<'a> {
    /// The checkout's files as they are.
    fn files(self) -> Source<'a> {
        Source::Dir(self.root)
    }

    /// The files of the commit <rev>.
    fn commit<'c>(self, rev: &'c str) -> Source<'c>
    where
        'a: 'c,
    {
        Source::Commit {
            git: self.git,
            repo: self.root,
            rev,
        }
    }

    /// The commit of origin/main, which fails when the repo has none. A
    /// command reads that one commit, though origin/main moves while it draws.
    fn main_commit(self) -> Result<String> {
        let commit = self.commit(MAIN).check().map_err(text)?;
        Ok(commit.expect("a commit source names a commit"))
    }

    /// The boards of <commit>, written into a scratch folder, which reads each
    /// with no run of git.
    fn export_mocks(self, commit: &str) -> Result<tempfile::TempDir> {
        let export = tempfile::tempdir().map_err(|e| format!("making a scratch folder: {e}"))?;
        boards::export(
            self.git,
            self.root,
            commit,
            &[MOCKS.to_string()],
            export.path(),
            "the boards",
        )
        .map_err(text)?;
        Ok(export)
    }

    /// The name of the repo: the folder of its main checkout.
    fn name(self) -> Result<String> {
        let common = boards::git_text(
            self.git.at(self.root).args([
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
            ]),
            "find the repo's main checkout",
        )
        .map_err(text)?;
        Path::new(common.trim())
            .parent()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| format!("{} has no main checkout", self.root.display()))
    }
}

/// What the command writes or prints.
enum Designs {
    All {
        into: PathBuf,
    },
    Boards {
        into: PathBuf,
        prefixes: Vec<String>,
    },
    Scratch {
        into: PathBuf,
        board: String,
    },
    ScratchList,
}

impl Designs {
    /// <args>, whose `--into` is from <here>.
    fn of(args: DesignsArgs, here: &Path) -> Designs {
        let DesignsArgs {
            prefixes,
            into,
            scratch,
            scratch_list,
        } = args;
        if scratch_list {
            return Designs::ScratchList;
        }
        let into = here.join(into.expect("clap asks for --into without --scratch-list"));
        match scratch {
            Some(board) => Designs::Scratch { into, board },
            None if prefixes.is_empty() => Designs::All { into },
            None => Designs::Boards { into, prefixes },
        }
    }
}

/// Runs `shots-checker designs <args>` in <here>. Returns whether it passed: it does
/// not when a board cannot be drawn, whose page says why.
pub(crate) fn command(args: DesignsArgs, here: &Path, repo: Repo) -> Result<bool> {
    match Designs::of(args, here) {
        Designs::All { into } => {
            let written = all::write(&into, repo)?;
            println!(
                "{} on {}, main at {}",
                count(written.boards, "board"),
                count(written.pages, "page"),
                &written.commit[..7]
            );
            finish(&into, &written.problems)
        }
        Designs::Boards { into, prefixes } => {
            let written = few::write(&into, repo, &prefixes)?;
            println!("{}", written.counts());
            finish(&into, &written.problems)
        }
        Designs::Scratch { into, board } => {
            let problems = scratch::draw(&into, repo, &board)?;
            // The view shows each problem in the board's place.
            for problem in &problems {
                drawing::log::note(problem);
            }
            finish(&into, &[])
        }
        Designs::ScratchList => {
            println!("{}", scratch::list(repo)?);
            Ok(true)
        }
    }
}

/// Notes <problems> and prints the link of the page written into <into>.
fn finish(into: &Path, problems: &[String]) -> Result<bool> {
    for problem in problems {
        drawing::log::note(problem);
    }
    let index = into.join("index.html");
    let link = Url::from_file_path(&index)
        .map_err(|()| format!("{} is no absolute path", index.display()))?;
    println!("{link}");
    Ok(problems.is_empty())
}

/// <n> of <thing>, such as "1 board" or "12 boards".
fn count(n: usize, thing: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {thing}{s}")
}

/// The sentence of a failure to read the design files.
fn text(error: boards::Error) -> String {
    error.text()
}

/// The board files in the mocks of the checkout at <top>, by name.
fn board_files(top: &Path) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(top.join(MOCKS))? {
        let file = entry?.file_name();
        let file = file.to_string_lossy();
        if file.ends_with(BOARD_SUFFIX) {
            files.push(file.into_owned());
        }
    }
    files.sort();
    Ok(files)
}

/// Writes <contents> into the file <path>.
fn write_file(path: &Path, contents: impl AsRef<[u8]>) -> Result<()> {
    std::fs::write(path, contents).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn make_folder(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|e| format!("making {}: {e}", folder.display()))
}

/// <value> as JSON to put inline in a `<script>`: `<` never appears in it as
/// itself, so no text in it can end the script.
fn script_json(value: &impl serde::Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)
        .map_err(|e| format!("writing the page's data: {e}"))?
        .replace('<', "\\u003c"))
}

/// <template> with each `@@NAME@@` replaced by its part, in one pass: a part
/// that holds such a marker is not filled again.
fn fill(template: &str, parts: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("@@") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let found = after.find("@@").and_then(|end| {
            let name = &after[..end];
            parts
                .iter()
                .find(|(part, _)| *part == name)
                .map(|(_, value)| (*value, &after[end + 2..]))
        });
        match found {
            Some((value, next)) => {
                out.push_str(value);
                rest = next;
            }
            None => {
                out.push_str("@@");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
