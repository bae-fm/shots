//! The `app <name> <platform>`, `shots-declared <app> <folder>...`,
//! `app-folders <app> <folder>...` and `app-plumbing <app> <file>...` lines of
//! a repo's `.shots`: the apps and the platform of each, the folders whose files
//! declare an app's shots, the folders of an app's own files and the build
//! plumbing files that configure only its compiles. builds reads all four; the
//! shots checker reads the first two and skips the rest.
//!
//! An app is what one lane builds. Its name is the first segment of every
//! shot and board name of the app, and its platform picks how the shots
//! checker declares, takes and reads its shots. An app whose name is a
//! platform's word (`mac`, `android`, `web`) runs on that platform and needs
//! no `app` line.

use crate::segment::is_segment;

/// A platform an app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Platform {
    Mac,
    Ios,
    Android,
    Gpui,
    Web,
}

impl Platform {
    /// Every platform.
    pub const ALL: [Platform; 5] = [Self::Mac, Self::Ios, Self::Android, Self::Gpui, Self::Web];

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "mac" => Some(Self::Mac),
            "ios" => Some(Self::Ios),
            "android" => Some(Self::Android),
            "gpui" => Some(Self::Gpui),
            "web" => Some(Self::Web),
            _ => None,
        }
    }

    /// The first segment of every name on this platform.
    pub fn word(self) -> &'static str {
        match self {
            Self::Mac => "mac",
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Gpui => "gpui",
            Self::Web => "web",
        }
    }

    /// The prefix of this platform's component names in the design system
    /// (`MacRow`, `AndroidCastRow`).
    pub fn component_prefix(self) -> &'static str {
        match self {
            Self::Mac => "Mac",
            Self::Ios => "Ios",
            Self::Android => "Android",
            Self::Gpui => "Gpui",
            Self::Web => "Web",
        }
    }
}

/// An app: the platform it runs on and its name. Apps order by platform, then
/// by name, so that the apps named for platforms keep the platforms' order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct App {
    pub platform: Platform,
    pub name: String,
}

impl App {
    /// The app that is named for <platform> and runs on it.
    pub fn named_for(platform: Platform) -> Self {
        Self {
            name: platform.word().to_string(),
            platform,
        }
    }
}

/// The most bytes an app's name has.
pub const APP_NAME_BYTES: usize = 32;

/// Whether <name> is an app's name (`name_fault`).
pub fn is_app_name(name: &str) -> bool {
    name_fault(name).is_none()
}

/// What keeps <name> from being an app's name, which is a name segment
/// (`segment::is_segment`) in at most `APP_NAME_BYTES` bytes.
fn name_fault(name: &str) -> Option<&'static str> {
    if name.len() > APP_NAME_BYTES {
        return Some("names an app in more than 32 bytes");
    }
    (!is_segment(name)).then_some("names an app that is not lower-case words joined by '-'")
}

/// The apps a repo's `.shots` names with `app` lines. An app named for a
/// platform needs no line, so `get` finds it with none.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Apps {
    named: Vec<App>,
}

impl Apps {
    /// The apps of the `app` lines of <text>, a `.shots` file. A line is
    /// wrong when it names no app or no platform, a platform other than
    /// `Platform`, more words, an app that an earlier line named, or a
    /// platform's word as the name of an app on another platform.
    pub fn read(text: &str) -> Result<Self, LineError> {
        let mut apps = Self::default();
        for line in text.lines().map(str::trim) {
            let mut words = line.split_whitespace();
            if words.next() != Some("app") {
                continue;
            }
            let bad = |why| LineError {
                line: line.to_string(),
                why,
            };
            let Some(name) = words.next() else {
                return Err(bad("names no app"));
            };
            if let Some(why) = name_fault(name) {
                return Err(bad(why));
            }
            let Some(platform) = words.next() else {
                return Err(bad("names its app and nothing else"));
            };
            let platform = Platform::parse(platform)
                .ok_or_else(|| bad("names a platform other than mac, ios, android, gpui or web"))?;
            if words.next().is_some() {
                return Err(bad("gives more than an app and its platform"));
            }
            if Platform::parse(name).is_some_and(|word| word != platform) {
                return Err(bad(
                    "names a platform's word as the name of an app on another platform",
                ));
            }
            if apps.named.iter().any(|app| app.name == name) {
                return Err(bad("names an app that an earlier line named"));
            }
            apps.named.push(App {
                name: name.to_string(),
                platform,
            });
        }
        Ok(apps)
    }

    /// The apps that `app` lines name, in the order written.
    pub fn named(&self) -> impl Iterator<Item = App> + '_ {
        self.named.iter().cloned()
    }

    /// The app called <name>: the one an `app` line names, else the one
    /// named for the platform whose word <name> is.
    pub fn get(&self, name: &str) -> Option<App> {
        self.named
            .iter()
            .find(|app| app.name == name)
            .cloned()
            .or_else(|| Platform::parse(name).map(App::named_for))
    }
}

/// A line that is wrong, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineError {
    pub line: String,
    pub why: &'static str,
}

impl LineError {
    /// The sentence that names the file, the line and what is wrong.
    pub fn text(&self) -> String {
        format!(".shots: the line {:?} {}", self.line, self.why)
    }
}

/// The app and folders of each `shots-declared` line of <text>, a `.shots`
/// file, in the order written, each folder without a trailing `/`. A line is
/// wrong when it names no app, an app that no `app` line and no platform's
/// word names, no folder, a folder outside the repo, or an app that an earlier
/// line declared.
pub fn declared(text: &str) -> Result<Vec<(App, Vec<String>)>, LineError> {
    declared_in(text, &Apps::read(text)?)
}

/// `declared`, for a caller that has read the apps of <text> already.
pub fn declared_in(text: &str, apps: &Apps) -> Result<Vec<(App, Vec<String>)>, LineError> {
    Harnesses::read(text, apps)?.folders()
}

/// An old reference can use a readable harness even when a different app
/// has an invalid folder. An unknown app makes the entire mapping ambiguous.
#[derive(Default)]
pub struct Harnesses {
    entries: Vec<(App, Result<Vec<String>, LineError>)>,
}

impl Harnesses {
    pub fn read(text: &str, apps: &Apps) -> Result<Self, LineError> {
        let mut harnesses = Self::default();
        for line in text.lines().map(str::trim) {
            let mut words = line.split_whitespace();
            if words.next() != Some("shots-declared") {
                continue;
            }
            let app = line_app(&mut words, apps, line)?;
            let bad = |why| LineError {
                line: line.to_string(),
                why,
            };
            if let Some((_, value)) = harnesses.entries.iter_mut().find(|(a, _)| *a == app) {
                if value.is_ok() {
                    *value = Err(bad("gives an app a second line of folders"));
                }
                continue;
            }
            harnesses.entries.push((app, line_paths(words, line)));
        }
        Ok(harnesses)
    }

    pub fn folders(&self) -> Result<Vec<(App, Vec<String>)>, LineError> {
        self.entries
            .iter()
            .map(|(app, folders)| Ok((app.clone(), folders.clone()?)))
            .collect()
    }

    /// The app called <name>, when a `shots-declared` line declares it,
    /// whether or not that line's folders are right.
    pub fn app(&self, name: &str) -> Option<&App> {
        self.entries
            .iter()
            .map(|(app, _)| app)
            .find(|app| app.name == name)
    }

    pub fn folders_of(&self, app: &str) -> Result<Option<Vec<String>>, LineError> {
        self.entries
            .iter()
            .find(|(a, _)| a.name == app)
            .map(|(_, folders)| folders.clone())
            .transpose()
    }
}

/// The app that the next word of the `.shots` line <line> names, read from
/// <words>.
fn line_app<'a>(
    words: &mut impl Iterator<Item = &'a str>,
    apps: &Apps,
    line: &str,
) -> Result<App, LineError> {
    let bad = |why| LineError {
        line: line.to_string(),
        why,
    };
    let Some(word) = words.next() else {
        return Err(bad("names no app"));
    };
    apps.get(word)
        .ok_or_else(|| bad("names no app (an app line or a platform's word gives one)"))
}

/// The paths that the rest of the `.shots` line <line> names, read from
/// <words>: one or more, each inside the repo and without a trailing `/`.
fn line_paths<'a>(
    words: impl Iterator<Item = &'a str>,
    line: &str,
) -> Result<Vec<String>, LineError> {
    let bad = |why| LineError {
        line: line.to_string(),
        why,
    };
    let paths: Vec<String> = words
        .map(|path| repo_folder(path).ok_or_else(|| bad("names a folder outside the repo")))
        .collect::<Result<_, _>>()?;
    if paths.is_empty() {
        return Err(bad("names its app and nothing else"));
    }
    Ok(paths)
}

/// <folder> without a trailing `/`; None when it is outside the repo.
fn repo_folder(folder: &str) -> Option<String> {
    if folder.starts_with('/') || folder.split('/').any(|part| part == "..") {
        None
    } else {
        Some(folder.trim_end_matches('/').to_string())
    }
}

/// The paths that a `.shots` file gives its apps.
#[derive(Debug, Default)]
pub struct AppPaths {
    /// The folders of each app, which `app-folders <app> <folder>...` lines
    /// name, in the order written, each folder without a trailing `/`. The
    /// folders hold the app's own files, such as its code and the code only
    /// its apps share; a folder may follow the lines of more than one app.
    pub folders: Vec<(App, Vec<String>)>,
    /// The files of each app that `app-plumbing <app> <file>...` lines name:
    /// the build plumbing that configures only that app's compiles, such as a
    /// Swift toolchain setting. A file may follow the lines of more than one
    /// app.
    pub plumbing: Vec<(App, Vec<String>)>,
}

/// The app folders and plumbing files of <text>, a `.shots` file. A line of
/// either kind is wrong when it names no app, an app that no `app` line and
/// no platform's word names, no path, a path outside the repo, or an app that
/// an earlier line of its kind named.
pub fn app_paths(text: &str) -> Result<AppPaths, LineError> {
    let apps = Apps::read(text)?;
    Ok(AppPaths {
        folders: paths_of(text, &apps, "app-folders")?,
        plumbing: paths_of(text, &apps, "app-plumbing")?,
    })
}

/// The paths that the lines of <text> starting with <keyword> give each app.
fn paths_of(text: &str, apps: &Apps, keyword: &str) -> Result<Vec<(App, Vec<String>)>, LineError> {
    let mut found: Vec<(App, Vec<String>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        let mut words = line.split_whitespace();
        if words.next() != Some(keyword) {
            continue;
        }
        let bad = |why| LineError {
            line: line.to_string(),
            why,
        };
        let app = line_app(&mut words, apps, line)?;
        let paths = line_paths(words, line)?;
        if found.iter().any(|(earlier, _)| *earlier == app) {
            return Err(bad("gives an app a second line of folders"));
        }
        found.push((app, paths));
    }
    Ok(found)
}

#[cfg(test)]
#[path = "app_build_tests.rs"]
mod tests;
