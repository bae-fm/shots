//! `shots-compare`, the comparing program: the steps that an app repo's Bazel
//! runs as actions to compare a take's shots with their boards (rules.bzl), so
//! that Bazel's action cache and its remote store keep each comparison by its
//! shots, its board pictures and this program.
//!
//! - `recheck` compares the pairs of a report again with this program
//!   (recheck.rs `findings_file`): a take, those of the base's report, so
//!   that it compares with findings of its own version whatever program made
//!   the base's run, and `builds shots check-program`, those of a cached
//!   run, to show what a change to the comparison clears and adds.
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
use crate::{CheckerVersions, capture, pairs, verify};
use clap::{Parser, Subcommand};
use drawing::failing::{Failing, WarningKind};
use drawing::names::Prefix;
use std::collections::BTreeSet;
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
        /// A warning kind that fails an app's scenes, as <app>:<kind>, such
        /// as android:moved, which a repo's .shots gives with a
        /// `shots-failing` line. Repeat for each.
        #[arg(long, value_parser = crate::failing::choice)]
        failing: Vec<(String, WarningKind)>,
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
        /// A scene of the prefix that the branch adds: its merge base does
        /// not declare it, so each finding of it fails the run. Repeat for
        /// each.
        #[arg(long)]
        added: Vec<String>,
        /// The commit the shots were taken of, for the report.
        #[arg(long)]
        commit: String,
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
        run(&root, &crate::own_versions()?, args)
    })();
    done.map(|()| true).unwrap_or_else(|message| {
        drawing::log::note(message);
        false
    })
}

/// Runs the comparison step with the checkout and checker versions supplied
/// by the caller.
pub fn run(root: &Path, versions: &CheckerVersions, args: &[String]) -> Result<(), String> {
    let cli =
        Cli::parse_from(std::iter::once("shots-compare").chain(args.iter().map(String::as_str)));
    match cli.step {
        Step::Recheck {
            report,
            into,
            failing,
        } => recheck(
            &report,
            &into,
            &versions.comparison,
            &failing.into_iter().collect(),
        ),
        Step::Match {
            taken,
            boards,
            names,
            into,
        } => {
            let (_, names) = drawing::draw_program::parse_names(root, &names)?;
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
            added,
            commit,
            into,
        } => compare(
            root,
            versions,
            &Comparing {
                app,
                prefix,
                windows,
                taken: &taken,
                matched: &matched,
                before: match (before_findings, before_report) {
                    (Some(findings), Some(report)) => Base::Run { findings, report },
                    (None, None) => Base::Nothing,
                    _ => unreachable!("clap refuses one of the base's flags without the other"),
                },
                added: added.into_iter().collect(),
                commit,
                into: &into,
            },
        ),
    }
}

fn recheck(report: &Path, into: &Path, version: &str, failing: &Failing) -> Result<(), String> {
    let text = crate::recheck::findings_file(report, version, failing)?;
    std::fs::write(into, text).map_err(|e| format!("cannot write {}: {e}", into.display()))
}

/// What a comparison compares with.
enum Base {
    /// The base's run: its findings as `recheck` wrote them, and its report.
    Run { findings: PathBuf, report: PathBuf },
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
    added: BTreeSet<String>,
    commit: String,
    into: &'a Path,
}

fn compare(root: &Path, versions: &CheckerVersions, job: &Comparing) -> Result<(), String> {
    let settings = crate::load_settings(root)?;
    let declared = crate::declared::read(root, &settings.declared).map_err(|e| e.to_string())?;
    let before = match &job.before {
        Base::Run { findings, report } => Some(Before::load_with_pictures(
            findings,
            report,
            &versions.comparison,
        )?),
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
        added: &job.added,
    })?;
    let base = before.as_ref().map(|b| b.commit().to_string());
    let header = crate::header(versions, &taken.names, job.commit.clone(), base, &outcome);
    let passed = crate::write_report(&outcome, &header, &job.into.join("report"))?;
    let exit_code = job.into.join(EXIT_CODE);
    std::fs::write(&exit_code, if passed { "0" } else { "1" })
        .map_err(|e| format!("cannot write {}: {e}", exit_code.display()))
}

#[cfg(test)]
#[path = "compare_program_tests.rs"]
mod tests;
