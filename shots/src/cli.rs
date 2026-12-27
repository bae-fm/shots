//! The shots checker's command line: its subcommands and their arguments.
//! What a subcommand does is in lib.rs and the modules it calls, so a change
//! to an argument's name or help text changes neither version of the checker
//! (builds' build_source.rs lists this file as unversioned): the pictures and
//! runs builds stores stay valid.

use clap::{Args, Parser, Subcommand};
use drawing::names::Prefix;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "shots-checker")]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) action: Action,
}

#[derive(Subcommand)]
pub(crate) enum Action {
    /// Name the canvas runtime copy that draws the boards.
    Runtime,
    /// Print the checker's boards version, each platform's capture version
    /// and its comparison version.
    Version,
    /// Check the shots the apps' shots tests took (a web app's, which the
    /// run takes from its stage) into shots/, a folder for each app. With
    /// --before, only pairs worse against that run fail the run, and the rest
    /// are listed; without it, every pair with a finding fails.
    Run {
        #[command(flatten)]
        selection: Selection,
        /// The findings.json of the run to compare with, written by this
        /// version of the checker, such as the run of the branch's merge base
        /// with origin/main, which builds passes. Repeat it to compare with
        /// several runs, as builds does for a run of several prefixes that
        /// each have a run of their own: a scene is compared with the run
        /// that checked it.
        #[arg(long, conflicts_with = "base")]
        before: Vec<PathBuf>,
        /// A scene that the branch adds: its merge base does not declare it,
        /// so each finding of it fails the run. A name that no shot declares
        /// fails the run. Repeat for each.
        #[arg(long, conflicts_with = "base")]
        added: Vec<String>,
        /// The folder the app's shots test wrote its shots into, which a mac,
        /// ios, android or gpui app needs.
        #[arg(long)]
        taken: Option<PathBuf>,
        /// The folder to write the shots and the report into, instead of
        /// shots/ in the checkout.
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// Print the board size of each scene a run of the same selection takes,
    /// as the app's shots test reads them to draw each component scene.
    BoardSizes {
        #[command(flatten)]
        selection: Selection,
        /// A folder of boards the drawing program drew (`shots-draw draw`),
        /// which holds each component scene's drawing; repeat for several.
        /// The command then draws none.
        #[arg(long = "boards")]
        boards: Vec<PathBuf>,
    },
    /// Print, as JSON, each scene a run of the same selection takes: its
    /// name, whether it is a component's, and, with --taken, the pixels per
    /// point of its shot, which its board is drawn at. With --taken the
    /// command lists usable scenes, explains failed captures and exits with
    /// a failure status if a capture failed.
    Scenes {
        #[command(flatten)]
        selection: Selection,
        /// The folder the app's shots test wrote its shots into.
        #[arg(long)]
        taken: Option<PathBuf>,
    },
    /// Check shots already taken against their boards.
    Check {
        /// The directory holding every app's PNGs and element lists.
        #[arg(long)]
        shots: PathBuf,
        /// The directory the report is written to, with the rendered boards.
        #[arg(long)]
        out: PathBuf,
        /// The commit the shots were taken at, for the report.
        #[arg(long)]
        sha: String,
    },
    /// Write a platform's harness, the code that takes an app's shots inside
    /// the app's own tests, into a folder that those tests compile. The command writes the folder whole, with a .gitignore that
    /// keeps it out of the app's commits, and leaves a folder that already
    /// holds this harness untouched. It refuses a folder that holds other
    /// files.
    Harness {
        /// The platform whose harness to write: mac, ios or android.
        platform: String,
        /// The folder to write, such as <app>/shots-harness.
        #[arg(long)]
        into: PathBuf,
    },
    /// Fail when a declared shot has no board.
    Lint,
    /// List each design-system component state that a board draws and no row
    /// of the component's preview shows: a value of a state prop, or a
    /// component no preview row draws, with the boards that draw it. A prop
    /// is part of a state when it is true, or a code word (a lower-case
    /// letter, then letters, digits, - and _) that the component never draws
    /// as words; children, callbacks, numbers, words, className and icon
    /// names (icon, name, or a prop that ends in Icon) are not. With
    /// --against, list only the states that the listing at that revision
    /// does not hold, and fail when there is one.
    States(StatesArgs),
    /// Print whether each named board or component preview draws alike at
    /// the two revisions. Give no selectors to compare every board and
    /// component preview from either revision.
    Draws(DrawsArgs),
    /// List each design-system component's preview rows whose shot its
    /// capture file does not declare, and each capture file with no
    /// preview. A component, or a row (`Component.row`), that
    /// `shots-design-only` names for an app is left out there and counted.
    /// The listing fails nothing.
    Components {
        /// A component to show with every row, such as MacRow; repeat for
        /// several. With none, every component with a row its capture file
        /// does not declare.
        components: Vec<String>,
    },
    /// Write the boards whose names start with a prefix as a page in the
    /// folder --into, each beside origin/main's where it differs, and print
    /// the page's link. With no prefix, write the page of all designs of
    /// origin/main.
    Designs(DesignsArgs),
}

/// The arguments of `designs`.
#[derive(Args)]
pub(crate) struct DesignsArgs {
    /// The start of a board's name, such as `mac.settings.` or
    /// `scratch.sort`; repeat for several.
    pub(crate) prefixes: Vec<String>,
    /// The folder to write the pages into, which the command replaces.
    #[arg(long, required_unless_present = "scratch_list")]
    pub(crate) into: Option<PathBuf>,
    /// Write the view of this one board of the checkout, beside the board on
    /// origin/main.
    #[arg(long, conflicts_with = "prefixes")]
    pub(crate) scratch: Option<String>,
    /// Print, as JSON, the scratch boards of each checkout of the repo.
    #[arg(long, conflicts_with_all = ["prefixes", "into", "scratch"])]
    pub(crate) scratch_list: bool,
}

#[derive(Args)]
pub(crate) struct Selection {
    /// An app to take shots of; repeat for several. With none, the apps of
    /// the --select prefixes, or every app the repo's .shots declares.
    #[arg(long = "app")]
    pub(crate) apps: Vec<String>,
    /// A board-name prefix: `mac.welcome.` is the Mac welcome boards,
    /// `mac.component.row.` one component's states. Repeat for several. With
    /// none, every shot the app declares.
    #[arg(long = "select", value_parser = Prefix::parse)]
    pub(crate) prefixes: Vec<Prefix>,
    /// Also take the shots that take the keyboard focus, which bring the app to
    /// the front.
    #[arg(long)]
    pub(crate) windows: bool,
    /// This is the run of the branch's merge base: a --select prefix that
    /// starts no declared shot selects none, because the branch adds those
    /// shots, and the run has no pairs for them. Without it, such a prefix
    /// fails the run.
    #[arg(long)]
    pub(crate) base: bool,
}

/// The arguments of `states`.
#[derive(Args)]
pub(crate) struct StatesArgs {
    /// Draw the boards and previews as they are at this revision, not as
    /// the working tree holds them.
    #[arg(long)]
    pub(crate) at: Option<String>,
    /// List only the states that the listing at this revision does not
    /// hold, and fail when there is one.
    #[arg(long)]
    pub(crate) against: Option<String>,
}

/// The arguments of `draws`.
#[derive(Args)]
pub(crate) struct DrawsArgs {
    /// The first revision.
    #[arg(long)]
    pub(crate) at: String,
    /// The revision to compare with.
    #[arg(long)]
    pub(crate) against: String,
    /// A board's name (`design/mocks/<name>.dc.html`); repeat for several.
    #[arg(long = "board")]
    pub(crate) boards: Vec<String>,
    /// A component's name, whose preview page is drawn; repeat for several.
    #[arg(long = "component")]
    pub(crate) components: Vec<String>,
}
