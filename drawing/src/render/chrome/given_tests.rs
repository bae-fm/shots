use super::Given;
use std::path::{Path, PathBuf};

#[test]
fn a_given_chrome_draws_with_one_font_and_a_short_temporary_folder_it_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("font.ttf");
    std::fs::write(&font, "a font").unwrap();
    let given = Given::new(Path::new("chrome/chrome"), Path::new("libraries"), &font).unwrap();
    let start = given.start();
    let value = |name: &str| {
        let (_, value) = start.env.iter().find(|(key, _)| *key == name).unwrap();
        PathBuf::from(value)
    };
    assert_eq!(
        start.executable,
        std::path::absolute("chrome/chrome").unwrap()
    );
    assert_eq!(
        value("LD_LIBRARY_PATH"),
        std::path::absolute("libraries").unwrap()
    );
    let temporary = value("TMPDIR");
    assert!(temporary.starts_with("/tmp"), "{}", temporary.display());
    assert_eq!(start.temporary, temporary);
    // Chrome's socket goes under the temporary folder, in folders of its own,
    // and its path has at most 107 bytes on Linux.
    assert!(temporary.as_os_str().len() < 40, "{}", temporary.display());
    let fonts = std::fs::read_to_string(value("FONTCONFIG_FILE")).unwrap();
    assert_eq!(fonts.matches("<dir>").count(), 1, "{fonts}");
    let folder = temporary.join("fonts");
    assert!(
        fonts.contains(&format!("<dir>{}</dir>", folder.display())),
        "{fonts}"
    );
    let found: Vec<_> = std::fs::read_dir(folder).unwrap().collect();
    assert_eq!(found.len(), 1);
    assert!(fonts.contains("<bool>false</bool>"), "{fonts}");
    drop(given);
    assert!(!temporary.exists());
}
