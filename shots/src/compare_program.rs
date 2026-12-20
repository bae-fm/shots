//! `shots-compare`, the comparing program: the steps that an app repo's Bazel
//! runs as actions to compare a take's shots with their boards (rules.bzl), so
//! that Bazel's action cache and its remote store keep each comparison by its
//! shots, its board pictures and this program.
//!
//! - `recheck` compares the pairs of the base's report again with this
//!   program, so that a take compares with findings of its own version
//!   whatever program made the base's run (recheck.rs `findings_file`).
//! - `match` checks a drawing group's shots against the drawings, without
//!   reference to a commit or a base.
//! - `compare` judges one prefix's matches against the base's findings and
//!   pictures. It writes the report, what it
//!   printed and its verdict into a folder, and exits 0 whenever it compared,
//!   so that Bazel keeps a run whose pairs fail as it keeps one whose pairs
//!   pass.
//!
//! The program's version, which the findings name, is a hash of the program
//! itself (`own_versions`).

use crate::before::Before;
use crate::names::Prefix;
use crate::settings::Settings;
use crate::{Checker, CheckerVersions, capture, pairs, verify};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "shots-compare")]
struct Cli {
    #[command(subcommand)]
    step: Step,
}

#[derive(Subcommand)]
enum Step {
    /// Compare the pairs of the report --report again, and write the
    /// report's findings.json as this program makes it into the file --into.
    Recheck {
        #[arg(long)]
        report: PathBuf,
        #[arg(long)]
        into: PathBuf,
    },
    /// Check an app's shots against one group of drawings.
    Match {
        #[arg(long)]
        taken: PathBuf,
        #[arg(long)]
        boards: PathBuf,
        #[arg(long = "name", required = true)]
        names: Vec<String>,
        #[arg(long)]
        into: PathBuf,
    },
    /// Compare the shots of one prefix of an app, in the repo of the working
    /// directory, with their boards, and write the report into --into.
    Compare {
        /// The app whose shots its test took.
        #[arg(long)]
        app: String,
        /// The prefix of the scenes to compare, such as mac.welcome.
        #[arg(long = "select", value_parser = Prefix::parse)]
        prefix: Prefix,
        /// The run took the shots that take the keyboard focus.
        #[arg(long)]
        windows: bool,
        /// The folder of the shots the app's shots test took.
        #[arg(long)]
        taken: PathBuf,
        /// A drawing folder and its match results. Repeat for each group.
        #[arg(long, num_args = 2, value_names = ["BOARDS", "RESULTS"])]
        matched: Vec<PathBuf>,
        /// The findings.json of the base's run, compared again by this
        /// program (`recheck`).
        #[arg(long, requires = "before_report")]
        before_findings: Option<PathBuf>,
        /// The report folder of the base's run, which holds its pictures.
        #[arg(long, requires = "before_findings")]
        before_report: Option<PathBuf>,
        /// Compare with an empty run of this commit, the base, which declares
        /// none of the prefix's scenes: every pair is new.
        #[arg(long, conflicts_with = "before_findings")]
        empty_before: Option<String>,
        /// The commit the shots were taken of, for the report.
        #[arg(long)]
        commit: String,
        /// The build volume, whose caches the checker is given.
        #[arg(long)]
        volume: PathBuf,
        #[arg(long)]
        into: PathBuf,
    },
}

/// The file of a comparison's folder that holds its verdict: 0 when no pair
/// fails the run, else 1.
pub const EXIT_CODE: &str = "exit-code";

/// Runs `shots-compare <args>`; true when the step did its work, whatever the
/// comparison found, after it printed why not.
pub fn main(args: &[String]) -> bool {
    let done = (|| {
        let root = std::env::current_dir()
            .map_err(|e| format!("cannot read the working directory: {e}"))?;
        let git = boards::Git::find().map_err(|e| e.to_string())?;
        run(&root, &crate::own_versions()?, &git, args)
    })();
    done.map(|()| true).unwrap_or_else(|message| {
        crate::log::note(message);
        false
    })
}

/// Runs the comparison step with the checkout and checker versions supplied
/// by the caller.
pub fn run(
    root: &Path,
    versions: &CheckerVersions,
    git: &boards::Git,
    args: &[String],
) -> Result<(), String> {
    let cli =
        Cli::parse_from(std::iter::once("shots-compare").chain(args.iter().map(String::as_str)));
    match cli.step {
        Step::Recheck { report, into } => recheck(&report, &into, &versions.comparison),
        Step::Match {
            taken,
            boards,
            names,
            into,
        } => {
            let (_, names) = crate::draw_program::parse_names(root, &names)?;
            pairs::check(&names, &taken, &boards, &into)
        }
        Step::Compare {
            app,
            prefix,
            windows,
            taken,
            matched,
            before_findings,
            before_report,
            empty_before,
            commit,
            volume,
            into,
        } => compare(
            root,
            versions,
            git,
            &Comparing {
                app,
                prefix,
                windows,
                taken: &taken,
                matched: &matched,
                before: match (before_findings, before_report, empty_before) {
                    (Some(findings), Some(report), None) => Base::Run { findings, report },
                    (None, None, Some(commit)) => Base::Empty(commit),
                    (None, None, None) => Base::Nothing,
                    _ => unreachable!("clap refuses any other set of the base's flags"),
                },
                commit,
                volume: &volume,
                into: &into,
            },
        ),
    }
}

fn recheck(report: &Path, into: &Path, version: &str) -> Result<(), String> {
    let text = crate::recheck::findings_file(report, version)?;
    std::fs::write(into, text).map_err(|e| format!("cannot write {}: {e}", into.display()))
}

/// What a comparison compares with.
enum Base {
    /// The base's run: its findings as `recheck` wrote them, and its report.
    Run { findings: PathBuf, report: PathBuf },
    /// An empty run of the base commit, which declares none of the scenes.
    Empty(String),
    /// Nothing: every pair with a finding fails the run.
    Nothing,
}

/// What `compare` reads and where it writes.
struct Comparing<'a> {
    app: String,
    prefix: Prefix,
    windows: bool,
    taken: &'a Path,
    matched: &'a [PathBuf],
    before: Base,
    commit: String,
    volume: &'a Path,
    into: &'a Path,
}

fn compare(
    root: &Path,
    versions: &CheckerVersions,
    git: &boards::Git,
    job: &Comparing,
) -> Result<(), String> {
    let folders = crate::draw_program::folders(job.volume);
    let checker = Checker {
        versions,
        folders: &folders,
        git,
    };
    let settings = Settings::load(root).map_err(|e| e.to_string())?;
    let declared = crate::declared::read(root, &settings.declared).map_err(|e| e.to_string())?;
    let before = match &job.before {
        Base::Run { findings, report } => Some(Before::load_with_pictures(
            findings,
            report,
            &versions.comparison,
        )?),
        Base::Empty(commit) => Some(Before::empty(commit)),
        Base::Nothing => None,
    };
    let matches = pairs::Matches::read(job.matched)?;
    let app = settings
        .app(&job.app)
        .ok_or_else(|| format!("The checker does not recognize the app '{}'.", job.app))?;
    let selected = capture::taken(
        &declared,
        &app,
        std::slice::from_ref(&job.prefix),
        job.windows,
        false,
    )
    .map_err(|e| e.to_string())?;
    let taken = capture::inspect(
        job.taken,
        &declared,
        &app,
        &settings.apps,
        selected,
        |name| matches.problems(job.taken, name),
    )
    .map_err(|e| e.to_string())?;
    let outcome = verify::verify(verify::Verification {
        root,
        settings: &settings,
        names: &taken.names,
        not_taken: &taken.not_taken,
        failed: &taken.failed,
        declared: &declared,
        shots_for: &|_| job.taken.to_path_buf(),
        pairs: verify::Pairs::Matched(matches),
        comparison: match &before {
            Some(before) => verify::Comparison::Before(before),
            None => verify::Comparison::Nothing,
        },
    })?;
    let base = before.as_ref().map(|b| b.commit().to_string());
    let header = crate::header(&checker, &taken.names, job.commit.clone(), base, &outcome);
    let passed = crate::write_report(&outcome, &header, &job.into.join("report"))?;
    let exit_code = job.into.join(EXIT_CODE);
    std::fs::write(&exit_code, if passed { "0" } else { "1" })
        .map_err(|e| format!("cannot write {}: {e}", exit_code.display()))
}

#[cfg(test)]
#[path = "compare_program_tests.rs"]
mod tests;
