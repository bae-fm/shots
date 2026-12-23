//! Board and shot names: `<app>.<area>.<screen>[.<state>]` for a screen and
//! `<app>.component.<thing>.<state>` for a design-system component's state.
//! The first segment names an app, whose platform picks the backend that
//! takes the shot (`boards::app_build`). A component every platform shares
//! (`Artwork`) has the same form, with the app of the shot it draws. Each
//! segment is lower-case words joined by `-`.

use boards::component_key::ComponentKey;
use boards::segment::is_segment;
use std::fmt;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NameError {
    #[error("'{0}' is not a board name: {1}")]
    Invalid(String, &'static str),
}

pub use boards::app_build::{App, Apps, Platform};

/// The extensions of a shot's picture and of its element list.
pub const EXTENSIONS: [&str; 2] = ["png", "json"];

/// The extension of the file in which a harness writes why it could not take
/// a scene.
pub const FAILED: &str = "failed";

/// The extensions of the files a harness writes for a scene: its picture and
/// its element list, or why it could not take the scene.
pub const WRITTEN: [&str; 3] = [EXTENSIONS[0], EXTENSIONS[1], FAILED];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Name {
    Screen(ScreenName),
    Component(ComponentName),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScreenName {
    app: App,
    area: String,
    screen: String,
    state: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ComponentName {
    app: App,
    thing: String,
    state: String,
}

impl Name {
    /// The name <text> gives, whose first segment is an app of <apps>.
    pub fn parse(text: &str, apps: &Apps) -> Result<Self, NameError> {
        Self::parse_with(text, |word| apps.get(word))
    }

    /// The name <text> gives, whose first segment is <app>'s name.
    pub fn parse_in(text: &str, app: &App) -> Result<Self, NameError> {
        Self::parse_with(text, |word| (word == app.name).then(|| app.clone()))
    }

    fn parse_with(text: &str, find: impl Fn(&str) -> Option<App>) -> Result<Self, NameError> {
        let (word, area, screen, state) = Self::parts(text)?;
        let app = find(word).ok_or_else(|| {
            NameError::Invalid(
                text.to_string(),
                "it starts with no app (an app line of .shots, or mac, ios, android, gpui, web)",
            )
        })?;
        match (area, state) {
            ("component", Some(state)) => Ok(Self::Component(ComponentName {
                app,
                thing: screen.to_string(),
                state: state.to_string(),
            })),
            _ => Ok(Self::Screen(ScreenName {
                app,
                area: area.to_string(),
                screen: screen.to_string(),
                state: state.map(str::to_owned),
            })),
        }
    }

    // Exact selections have the same shape as names, before the run knows
    // which platform the repo assigns to the app.
    fn parts(text: &str) -> Result<(&str, &str, &str, Option<&str>), NameError> {
        let invalid = |why| NameError::Invalid(text.to_string(), why);
        let segments: Vec<_> = text.split('.').collect();
        if !segments.iter().all(|s| is_segment(s)) {
            return Err(invalid("every segment is lower-case words joined by '-'"));
        }
        match segments[..] {
            [app, area, screen, state] => Ok((app, area, screen, Some(state))),
            [_, "component", ..] => Err(invalid("a component is component.<thing>.<state>")),
            [app, area, screen] => Ok((app, area, screen, None)),
            _ => Err(invalid("a screen is <area>.<screen>[.<state>]")),
        }
    }
}

impl Name {
    pub fn app(&self) -> &App {
        match self {
            Self::Screen(s) => &s.app,
            Self::Component(c) => &c.app,
        }
    }

    pub fn platform(&self) -> Platform {
        self.app().platform
    }

    /// The file a shot writes with `extension` (`png` or `json`):
    /// `<name>@<file word>.<extension>`.
    pub fn file_name(&self, extension: &str) -> String {
        format!(
            "{self}@{}.{extension}",
            crate::backend::of(self.platform()).file_word
        )
    }

    /// The shot of <app> a file in a capture directory belongs to, when its
    /// name has the form of a shot file of the app: its suffix is its
    /// platform's file word, and its stem starts with the app's name or with
    /// no name of an app of <apps>.
    pub fn from_file_name(
        app: &App,
        apps: &Apps,
        file_name: &str,
    ) -> Option<Result<Self, NameError>> {
        let word = crate::backend::of(app.platform).file_word;
        let stem = WRITTEN
            .iter()
            .find_map(|extension| file_name.strip_suffix(&format!("@{word}.{extension}")))?;
        // A file of another app of <apps> that shares the platform's file
        // word is no file of this app.
        let first = stem.split('.').next().unwrap_or_default();
        if first != app.name && stem.contains('.') && apps.get(first).is_some() {
            return None;
        }
        Some(Self::parse_in(stem, app))
    }
}

/// An exact capture request starts with `=`. For a prefix, the scene starts with
/// the prefix, or the prefix is the scene's name and a trailing dot, so
/// `mac.welcome.` selects the scene `mac.welcome` as well as every scene under
/// it.
pub fn selects(prefix: &str, name: &str) -> bool {
    match prefix.strip_prefix('=') {
        Some(exact) => exact == name,
        None => name.starts_with(prefix) || prefix.strip_suffix('.') == Some(name),
    }
}

/// The start of board names a run is limited to: `mac.welcome.` is the Mac
/// welcome boards, `mac.component.row.` one component's states. A prefix names
/// its app by the first segment, which the run's `.shots` says is an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    text: String,
}

impl Prefix {
    pub fn parse(text: &str) -> Result<Self, NameError> {
        let invalid = |why| NameError::Invalid(text.to_string(), why);
        let app = match text.strip_prefix('=') {
            Some(name) => Name::parts(name)?.0,
            None => {
                let (app, rest) = text
                    .split_once('.')
                    .ok_or_else(|| invalid("a prefix is an app and a dot at least"))?;
                if !rest
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
                {
                    return Err(invalid(
                        "a prefix is lower-case words joined by '-' and '.'",
                    ));
                }
                app
            }
        };
        if !boards::app_build::is_app_name(app) {
            return Err(invalid("it starts with no app name"));
        }
        Ok(Self {
            text: text.to_string(),
        })
    }

    /// The prefix of every shot of <app>.
    pub fn all_of(app: &App) -> Self {
        Self {
            text: format!("{}.", app.name),
        }
    }

    /// The name of the app the prefix starts with.
    pub fn app(&self) -> &str {
        self.text
            .trim_start_matches('=')
            .split_once('.')
            .expect("a selection names an app and a dot")
            .0
    }

    pub fn matches(&self, name: &Name) -> bool {
        selects(&self.text, &name.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl ComponentName {
    /// The design-system component the shot draws, among <previews>: the one
    /// whose key (`ComponentKey::of`) is the shot's platform and thing, so
    /// `cast-row` on Android is `AndroidCastRow` and `qr-scanner` on mac is
    /// `MacQRScanner`. A thing with no preview under its platform but one with
    /// no platform, such as `artwork` (`Artwork`), is a component both
    /// platforms share; the shot's platform stays in its `@<platform>` file
    /// suffix. A thing with neither preview names the platform's component, so
    /// a missing preview is reported under that name.
    pub fn component(&self, previews: &Previews) -> String {
        let find = |platform: Option<Platform>| {
            previews
                .components
                .iter()
                .find(|(_, key)| {
                    key.platform == platform.map(Platform::word) && key.thing == self.thing
                })
                .map(|(name, _)| name.clone())
        };
        find(Some(self.app.platform))
            .or_else(|| find(None))
            .unwrap_or_else(|| {
                format!(
                    "{}{}",
                    self.app.platform.component_prefix(),
                    pascal_case(&self.thing)
                )
            })
    }

    pub fn state(&self) -> &str {
        &self.state
    }
}

/// The name of the shot of the preview row <state> of the component <key>
/// names (`boards::component_key`) of <app>.
pub fn component_shot(key: &ComponentKey, app: &App, state: &str) -> Result<Name, NameError> {
    Name::parse_in(&format!("{}{state}", key.prefix(&app.name)), app)
}

/// The design-system components of a repo that have a preview: each folder
/// `boards::preview::preview_folders` names.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Previews {
    /// The folders whose name is a component's name, by name, each with its
    /// key.
    pub components: Vec<(String, ComponentKey)>,
    /// The folders whose name is no component's name, by name, which no shot
    /// can draw.
    pub unnamed: Vec<String>,
}

impl Previews {
    /// The previews of the repo at <root>; none when it has no components
    /// folder.
    pub fn of(root: &std::path::Path) -> Result<Self, String> {
        let mut previews = Self::default();
        for name in boards::preview::preview_folders(root).map_err(|e| e.to_string())? {
            match ComponentKey::of(&name) {
                Some(key) => previews.components.push((name, key)),
                None => previews.unnamed.push(name),
            }
        }
        Ok(previews)
    }
}

/// <thing>, lower-case words joined by `-`, in PascalCase: the name a
/// component of that thing has when no word of it is a run of capitals.
fn pascal_case(thing: &str) -> String {
    thing
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

impl serde::Serialize for Name {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Screen(s) => {
                write!(f, "{}.{}.{}", s.app.name, s.area, s.screen)?;
                match &s.state {
                    Some(state) => write!(f, ".{state}"),
                    None => Ok(()),
                }
            }
            Self::Component(c) => {
                write!(f, "{}.component.{}.{}", c.app.name, c.thing, c.state)
            }
        }
    }
}

/// The id of a preview row's state: its name in lower-case words joined by
/// `-` (`Nested, off` is `nested-off`).
pub fn state_id(row_name: &str) -> String {
    let mut words = Vec::new();
    let mut word = String::new();
    for c in row_name.chars() {
        if c.is_ascii_alphanumeric() {
            word.push(c.to_ascii_lowercase());
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words.join("-")
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
