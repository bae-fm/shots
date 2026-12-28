//! The checker's settings: the lines of a repo's `.shots`. This program
//! reads the `app` lines, the `app-shots` lines and those that start with
//! `shots-`, and refuses a `shots-` line it does not know.
//!
//! ```text
//! app windows web
//! shots-stage windows ./stage.sh {shot}
//! shots-declared mac app-macos/Shots
//! shots-declared android app-android/src/test/java/app/shots
//! shots-preview .preview-row .preview-name .preview-cell
//! shots-preview-calls N W
//! shots-unshot .keyboard
//! shots-animated .spinner
//! shots-picture img.artwork
//! shots-design-only mac AppIcon Sym
//! shots-design-only android Logo.inline Logo.sheep
//! shots-slot .preview-slot
//! shots-glyph svg.glyph
//! shots-window mac .window, .sheet
//! shots-focus mac .input-focused
//! shots-selection mac .selection
//! shots-body-class android preview-android
//! shots-failing android moved
//! app-shots mac //app-macos:compared_shots
//! ```
//!
//! - `app <name> <platform>`: an app and the platform whose backend takes its
//!   shots (`boards::app_build`). An app named for a platform (`mac`) needs
//!   no line. Every other line below names an app by its name.
//! - `app-shots <app> <test>`: the test that draws the app's scenes and
//!   compares each with its board (shots/shots_test.bzl), which
//!   `shots-test select` writes into its selection. The app is `mac`, `ios`,
//!   `android` or `gpui`.
//! - `shots-stage <app> <command>...`: for an app of the web platform, the
//!   command that serves the page of one shot
//!   (`{shot}` stands for the shot's name), run from the repo's top
//!   (shots/src/capture/web.rs).
//! - `shots-declared <app> <folder>...`: the folders of the harness source
//!   that declares the app's shots (shots/src/declared.rs). GPUI reads each folder
//!   with its subfolders. Swift, Kotlin and web read each folder's own files
//!   and its Components folder.
//! - `shots-preview <row> <name> <cell>`: the CSS selectors of a component
//!   preview's rows, of a row's state name, and of the part of a row that
//!   draws the state (render/preview.rs).
//! - `shots-preview-calls <function>...`: the functions a preview page calls
//!   with a row's name as the first string argument, which the lint reads to
//!   find a preview's states without a browser (shots/src/lint.rs).
//! - `shots-design-only <app> <Component>...`: the components the
//!   design draws and the app has no view for (an app icon's
//!   artwork, a glyph library), whose preview rows have no shot and never
//!   will, so the listing of component capture files leaves them out and
//!   says how many (shots/src/component_files.rs). `Component.row` marks one row of
//!   the component's preview, named by its id (`Nested, off` is
//!   `nested-off`), for an app that draws the component's other rows
//!   and not that one; the other rows keep their shots.
//! - `shots-unshot <selector>...`: the parts of a board the app draws no
//!   counterpart for, such as an on-screen keyboard, which the picture
//!   comparison leaves out (render/read.rs).
//! - `shots-animated <selector>...`: the parts of a board that animate in
//!   the app, such as a spinner inside a button. The checker leaves their
//!   pixels out on both sides, and those within the tolerance of a drawing's
//!   edge around them, as the app may draw the part that far off.
//! - `shots-picture <selector>...`: the pictures whose interiors the
//!   checker compares in 4 pt blocks.
//!
//! Six lines mark what the repo's design system draws that the checker must
//! tell apart. A selector is the rest of its line, one CSS selector or a
//! selector list. A repo with no such line has none of what the line marks.
//!
//! - `shots-slot <selector>`: a container's stand-in for its content, which
//!   its preview draws; the comparison leaves out what either side holds
//!   inside its box (render/read.rs, shots/src/compare.rs).
//! - `shots-glyph <selector>`: a glyph, drawn as its ink with margins for the
//!   rest of its room, whose ink boxes the button or link that holds it
//!   (render/read.rs).
//! - `shots-window <app> <selector>`: the elements of the app's boards that
//!   draw a window, whose shape the comparison reads the corners of the
//!   app's native window against (render/read.rs).
//! - `shots-focus <app> <selector>`: the elements of the app's boards that
//!   draw a field's keyboard focus, such as its focus ring. The board of an
//!   app with this line states each field's focus: a field has it when the
//!   middle of an element the selector matches lies in the field's box. Where
//!   that middle lies in the boxes of several fields, the field that nothing
//!   is drawn over has it (render/read.rs).
//! - `shots-selection <app> <selector>`: the elements of the app's boards
//!   that draw a field's text selection, whose text is the selected words,
//!   in a field as `shots-focus` places them. The board of an app with this
//!   line states each field's selection, and a field with no such element
//!   selects none.
//! - `shots-body-class <app> <class>`: the class the body of a component
//!   preview's page gets when it is drawn for the app, so that a preview that
//!   several apps shoot draws on each one's own surface (render/preview.rs).
//!
//! - `shots-failing <app> <kind>...`: the warning kinds that fail the app's
//!   scenes, each named as findings.json names it: `moved`, `resized`,
//!   `font-size`, `font-weight`, `font-family`, `font-unavailable`, `spaces`,
//!   `line-breaks`, `ink-weight`, `colour`, `foreground-colour`,
//!   `text-colour-unavailable`, `size`, `region`, `slot`, `window-corners` or
//!   `window-buttons`. A warning of such a kind counts as a finding
//!   (failing.rs). Every other warning stays a warning.

use crate::failing::{Failing, WarningKind};
use crate::names::{App, Apps, Platform};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A `shots-design-only` name split into its component and, for the form
/// `Component.row`, the id of one row of the component's preview.
pub fn split_design_only(name: &str) -> (&str, Option<&str>) {
    match name.split_once('.') {
        Some((component, row)) => (component, Some(row)),
        None => (name, None),
    }
}

/// What <line>, which starts with the word <word>, holds after it.
fn after<'a>(line: &'a str, word: &str) -> &'a str {
    line[word.len()..].trim_start()
}

/// What <entries>, which give each of their apps one value, give <app>, if
/// anything.
pub fn of_app<'a, T>(entries: &'a [(App, T)], app: &App) -> Option<&'a T> {
    entries
        .iter()
        .find(|(a, _)| a == app)
        .map(|(_, value)| value)
}

/// The file the settings are read from, at the repo's top.
pub const FILE: &str = ".shots";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, String),
    #[error("{FILE}: the line {0:?} {1}")]
    Line(String, &'static str),
    #[error("{FILE}: the line {0:?} names {1:?}, which is no warning kind")]
    Kind(String, String),
    #[error("{FILE} has no shots-preview line, which drawing the component {0} needs")]
    NoPreview(String),
}

/// What a line says when its app is no app of the file.
const NO_APP: &str = "names no app (an app line or a platform's word gives one)";

/// How a component preview's rows are marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub(crate) row: String,
    pub(crate) name: String,
    pub(crate) cell: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The apps the `app` lines name.
    pub apps: Apps,
    /// Each app's stage command, in the order written. Drawing runs none; the
    /// checker refuses one of an app whose own tests take its shots.
    pub stage: Vec<(App, Stage)>,
    /// Each app's declaration folders, relative to the repo's top.
    pub declared: Vec<(App, Vec<String>)>,
    /// Each app's test that draws and compares its scenes (`app-shots`), in
    /// the order written.
    pub tests: Vec<(App, String)>,
    pub(crate) preview: Option<Preview>,
    pub preview_calls: Vec<String>,
    pub(crate) unshot: Vec<String>,
    pub(crate) animated: Vec<String>,
    pub(crate) pictures: Vec<String>,
    /// Each component an app draws for the design only, in the order written.
    pub design_only: Vec<(App, String)>,
    pub(crate) slot: Option<String>,
    pub(crate) glyph: Option<String>,
    /// Each app's window selector, in the order written.
    pub(crate) window: Vec<(App, String)>,
    /// Each app's focus selector, in the order written.
    pub(crate) focus: Vec<(App, String)>,
    /// Each app's text selection selector, in the order written.
    pub(crate) selection: Vec<(App, String)>,
    /// Each app's preview body class, in the order written.
    pub(crate) body_class: Vec<(App, String)>,
    /// The warning kinds that fail each app's scenes.
    pub failing: Failing,
}

/// One `shots-stage` line's command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// The line, which an error about the command names.
    pub line: String,
    pub command: Vec<String>,
}

/// The selectors and the class that one app's boards are drawn and read with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Markers<'a> {
    /// The parts the app draws no counterpart for (`shots-unshot`).
    pub(crate) unshot: &'a [String],
    pub(crate) animated: &'a [String],
    pub(crate) pictures: &'a [String],
    pub(crate) slot: Option<&'a str>,
    pub(crate) glyph: Option<&'a str>,
    pub(crate) window: Option<&'a str>,
    /// What draws a field's keyboard focus (`shots-focus`).
    pub(crate) focus: Option<&'a str>,
    /// What draws a field's text selection (`shots-selection`).
    pub(crate) selection: Option<&'a str>,
    pub(crate) body_class: Option<&'a str>,
}

/// The lines of <text>, a repo's `.shots`, that drawing the boards of <apps>
/// reads: an edit to another line, such as the list of an app's design-only
/// components, changes no drawing. A marker line has what <matching> keeps of
/// its selectors, as `Settings::matching` gives them, and a line that keeps
/// none is left out.
pub(crate) fn drawing_lines(
    text: &str,
    apps: &BTreeSet<&App>,
    matching: impl Fn(&str) -> Option<String>,
) -> String {
    let drawn = |line: &str| {
        let mut words = line.split_whitespace();
        let keyword = words.next().unwrap_or_default();
        let whole = || Some(line.to_string());
        match keyword {
            "app" | "shots-window" | "shots-focus" | "shots-selection" | "shots-body-class" => {
                words
                    .next()
                    .filter(|name| apps.iter().any(|app| app.name == *name))
                    .and_then(|_| whole())
            }
            "shots-unshot" | "shots-animated" | "shots-picture" => {
                let kept: Vec<String> = words.filter_map(&matching).collect();
                (!kept.is_empty()).then(|| format!("{keyword} {}", kept.join(" ")))
            }
            "shots-slot" | "shots-glyph" => {
                matching(after(line, keyword)).map(|kept| format!("{keyword} {kept}"))
            }
            "shots-stage"
            | "shots-declared"
            | "shots-preview-calls"
            | "shots-design-only"
            | "shots-failing" => None,
            _ => keyword.starts_with("shots-").then(whole).flatten(),
        }
    };
    text.lines()
        .map(str::trim)
        .filter_map(drawn)
        .map(|line| format!("{line}\n"))
        .collect()
}

impl Settings {
    /// The settings of the repo at <root>; none when it has no `.shots`.
    pub fn load(root: &Path) -> Result<Self, SettingsError> {
        let path = root.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(SettingsError::Read(path, e.to_string())),
        }
    }

    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        let mut settings = Self::default();
        let line_error = |e: boards::app_build::LineError| SettingsError::Line(e.line, e.why);
        settings.apps = Apps::read(text).map_err(line_error)?;
        settings.declared =
            boards::app_build::declared_in(text, &settings.apps).map_err(line_error)?;
        for line in text.lines().map(str::trim) {
            let mut words = line.split_whitespace();
            let Some(keyword) = words.next() else {
                continue;
            };
            if keyword != "app-shots" && !keyword.starts_with("shots-") {
                continue;
            }
            let bad = |why| SettingsError::Line(line.to_string(), why);
            let rest: Vec<String> = words.map(str::to_string).collect();
            match keyword {
                "app-shots" => {
                    let [app, test] = rest.as_slice() else {
                        return Err(bad("needs an app and its test"));
                    };
                    let app = settings.app(app).ok_or_else(|| bad(NO_APP))?;
                    if app.name != app.platform.word() || app.platform == Platform::Web {
                        return Err(bad(
                            "names an app whose scenes no test compares: mac, ios, android or gpui",
                        ));
                    }
                    if of_app(&settings.tests, &app).is_some() {
                        return Err(bad("gives an app a second test"));
                    }
                    settings.tests.push((app, test.clone()));
                }
                "shots-stage" => {
                    let [app, value @ ..] = rest.as_slice() else {
                        return Err(bad("names no app"));
                    };
                    let app = settings.app(app).ok_or_else(|| bad(NO_APP))?;
                    if value.is_empty() {
                        return Err(bad("names its app and nothing else"));
                    }
                    if of_app(&settings.stage, &app).is_some() {
                        return Err(bad("gives an app a second command"));
                    }
                    settings.stage.push((
                        app,
                        Stage {
                            line: line.to_string(),
                            command: value.to_vec(),
                        },
                    ));
                }
                "shots-slot" | "shots-glyph" => {
                    let selector = after(line, keyword);
                    if selector.is_empty() {
                        return Err(bad("names nothing"));
                    }
                    let (marker, repeats) = if keyword == "shots-slot" {
                        (&mut settings.slot, "repeats shots-slot")
                    } else {
                        (&mut settings.glyph, "repeats shots-glyph")
                    };
                    if marker.replace(selector.to_string()).is_some() {
                        return Err(bad(repeats));
                    }
                }
                "shots-window" | "shots-focus" | "shots-selection" | "shots-body-class" => {
                    let [name, value @ ..] = rest.as_slice() else {
                        return Err(bad("names no app"));
                    };
                    let app = settings.app(name).ok_or_else(|| bad(NO_APP))?;
                    if value.is_empty() {
                        return Err(bad("names its app and nothing else"));
                    }
                    let selector = after(after(line, keyword), name).to_string();
                    let (markers, marker, second) = match keyword {
                        "shots-window" => (
                            &mut settings.window,
                            selector,
                            "gives an app a second window selector",
                        ),
                        "shots-focus" => (
                            &mut settings.focus,
                            selector,
                            "gives an app a second focus selector",
                        ),
                        "shots-selection" => (
                            &mut settings.selection,
                            selector,
                            "gives an app a second selection selector",
                        ),
                        _ => {
                            let [class] = value else {
                                return Err(bad("gives more than one class"));
                            };
                            if class.starts_with('.') {
                                return Err(bad("gives a selector where a class's name goes"));
                            }
                            (
                                &mut settings.body_class,
                                class.clone(),
                                "gives an app a second body class",
                            )
                        }
                    };
                    if of_app(markers, &app).is_some() {
                        return Err(bad(second));
                    }
                    markers.push((app, marker));
                }
                // boards::app_build reads these lines, as builds does.
                "shots-declared" => {}
                "shots-preview" => {
                    let [row, name, cell] = rest.as_slice() else {
                        return Err(bad("needs the selectors of a row, its name and its cell"));
                    };
                    let preview = Preview {
                        row: row.clone(),
                        name: name.clone(),
                        cell: cell.clone(),
                    };
                    if settings.preview.replace(preview).is_some() {
                        return Err(bad("repeats shots-preview"));
                    }
                }
                "shots-design-only" => {
                    let [app, components @ ..] = rest.as_slice() else {
                        return Err(bad("names no app"));
                    };
                    let app = settings.app(app).ok_or_else(|| bad(NO_APP))?;
                    if components.is_empty() {
                        return Err(bad("names no component"));
                    }
                    for component in components {
                        match split_design_only(component) {
                            ("", _) => return Err(bad("names no component")),
                            (_, Some("")) => return Err(bad("names no row")),
                            _ => settings.design_only.push((app.clone(), component.clone())),
                        }
                    }
                }
                "shots-failing" => {
                    let [app, kinds @ ..] = rest.as_slice() else {
                        return Err(bad("names no app"));
                    };
                    let app = settings.app(app).ok_or_else(|| bad(NO_APP))?;
                    if kinds.is_empty() {
                        return Err(bad("names no warning kind"));
                    }
                    for word in kinds {
                        let kind = WarningKind::named(word)
                            .ok_or_else(|| SettingsError::Kind(line.to_string(), word.clone()))?;
                        settings.failing.insert(&app.name, kind);
                    }
                }
                "shots-preview-calls" | "shots-unshot" | "shots-animated" | "shots-picture" => {
                    if rest.is_empty() {
                        return Err(bad("names nothing"));
                    }
                    let target = match keyword {
                        "shots-preview-calls" => &mut settings.preview_calls,
                        "shots-unshot" => &mut settings.unshot,
                        "shots-animated" => &mut settings.animated,
                        "shots-picture" => &mut settings.pictures,
                        _ => unreachable!("the arm matches the four list settings"),
                    };
                    target.extend(rest);
                }
                _ => return Err(bad("is no line shots knows")),
            }
        }
        Ok(settings)
    }

    /// The app called <name>, when an `app` line or a platform's word gives it.
    pub fn app(&self, name: &str) -> Option<App> {
        self.apps.get(name)
    }

    /// The apps the settings declare shots of, in name order.
    pub fn declaring_apps(&self) -> Vec<App> {
        let mut apps: Vec<App> = self.declared.iter().map(|(a, _)| a.clone()).collect();
        apps.sort();
        apps
    }

    /// These settings as the pages that <matching> knows are drawn and read
    /// with: of each marker setting that names parts of a page
    /// (`shots-unshot`, `shots-animated`, `shots-picture`, `shots-slot` and
    /// `shots-glyph`), what <matching> keeps of each selector list.
    pub(crate) fn matching(&self, matching: impl Fn(&str) -> Option<String>) -> Self {
        let mut settings = self.clone();
        for list in [
            &mut settings.unshot,
            &mut settings.animated,
            &mut settings.pictures,
        ] {
            *list = list.iter().filter_map(|one| matching(one)).collect();
        }
        for one in [&mut settings.slot, &mut settings.glyph] {
            *one = one.as_deref().and_then(&matching);
        }
        settings
    }

    /// What <app>'s boards are drawn and read with.
    pub fn markers(&self, app: &App) -> Markers<'_> {
        Markers {
            unshot: &self.unshot,
            animated: &self.animated,
            pictures: &self.pictures,
            slot: self.slot.as_deref(),
            glyph: self.glyph.as_deref(),
            window: of_app(&self.window, app).map(String::as_str),
            focus: of_app(&self.focus, app).map(String::as_str),
            selection: of_app(&self.selection, app).map(String::as_str),
            body_class: of_app(&self.body_class, app).map(String::as_str),
        }
    }

    /// The preview markers, which drawing component <component> needs.
    pub fn preview(&self, component: &str) -> Result<&Preview, SettingsError> {
        self.preview
            .as_ref()
            .ok_or_else(|| SettingsError::NoPreview(component.to_string()))
    }
}

/// The CSS selector of a component preview row's state name, from the
/// `shots-preview` line in the shots checker's settings, if they have one.
pub fn preview_name_selector(config: &str) -> Result<Option<String>, String> {
    let settings = Settings::parse(config).map_err(|e| e.to_string())?;
    Ok(settings.preview.map(|preview| preview.name))
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
