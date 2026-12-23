use super::*;
use drawing::names::Apps;
use std::path::Path;

pub(crate) use drawing::element_list::fixture::LIST;

pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
    png_of(width, height, |_, _| [17, 17, 25, 255])
}

/// The PNG of a picture <width> by <height> pixels whose pixel at (x, y) is
/// <pixel>(x, y).
pub(crate) fn png_of(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

/// What comparing `LIST` with itself records of the elements it read.
pub(crate) fn list_seen() -> crate::findings_file::Seen {
    let entries = crate::compare::normalize::entries(&ElementList::parse(LIST).unwrap().elements);
    crate::findings_file::Seen::of(&entries, &entries)
}

/// Writes `name`'s PNG, `width` by `height` pixels, and its element list.
pub(crate) fn write_pair(dir: &Path, name: &Name, list: &str, width: u32, height: u32) {
    std::fs::write(dir.join(name.file_name("json")), list).unwrap();
    std::fs::write(dir.join(name.file_name("png")), png(width, height)).unwrap();
}

#[test]
fn a_shot_loads_its_list_and_its_picture() {
    let dir = tempfile::tempdir().unwrap();
    let name = Name::parse("mac.welcome.a", &Apps::default()).unwrap();
    write_pair(dir.path(), &name, LIST, 800, 380);
    let shot = Shot::load(dir.path(), &name).unwrap();
    assert_eq!((shot.picture.width, shot.picture.height), (800, 380));
    assert_eq!(shot.picture.pixels.len(), 800 * 380 * 4);
    assert_eq!(&shot.picture.pixels[..4], &[17, 17, 25, 255]);
    assert!(
        shot.problems(&name).is_empty(),
        "{:?}",
        shot.problems(&name)
    );
}

#[test]
fn a_shot_whose_files_disagree_is_inconsistent() {
    let dir = tempfile::tempdir().unwrap();
    let name = Name::parse("mac.welcome.b", &Apps::default()).unwrap();
    write_pair(dir.path(), &name, LIST, 640, 380);
    let problems = Shot::load(dir.path(), &name).unwrap().problems(&name);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("names the board mac.welcome.a"));
    assert!(problems[1].contains("640x380 pixels, not the list's 800x380"));
}

#[test]
fn a_picture_within_a_pixel_of_the_list_size_agrees() {
    let dir = tempfile::tempdir().unwrap();
    let name = Name::parse("mac.welcome.a", &Apps::default()).unwrap();
    write_pair(dir.path(), &name, LIST, 799, 381);
    assert!(
        Shot::load(dir.path(), &name)
            .unwrap()
            .problems(&name)
            .is_empty()
    );
}

#[test]
fn unreadable_files_fail_to_load() {
    let dir = tempfile::tempdir().unwrap();
    let name = Name::parse("mac.welcome.a", &Apps::default()).unwrap();
    assert!(matches!(
        Shot::load(dir.path(), &name),
        Err(ShotError::List(ListError::Read(..)))
    ));
    write_pair(dir.path(), &name, "{}", 800, 380);
    assert!(matches!(
        Shot::load(dir.path(), &name),
        Err(ShotError::List(ListError::Parse(..)))
    ));
    write_pair(dir.path(), &name, LIST, 800, 380);
    std::fs::write(dir.path().join(name.file_name("png")), "not a png").unwrap();
    assert!(matches!(
        Shot::load(dir.path(), &name),
        Err(ShotError::Picture(..))
    ));
}

fn gpui_capture_list() -> String {
    LIST.replace("mac.welcome.a", "gpui.welcome.a")
        .replace("macos", "gpui")
}

#[test]
fn gpui_capture_reads_the_pair_in_points() {
    let temp = tempfile::tempdir().unwrap();
    let name = Name::parse("gpui.welcome.a", &Apps::default()).unwrap();
    write_pair(temp.path(), &name, &gpui_capture_list(), 800, 380);
    let shot = crate::capture::read_scene(temp.path(), &name).unwrap();
    assert_eq!(shot.list.elements[2].bounds.x, 300.0);
    assert_eq!(shot.list.elements[2].parent, Some(1));
}

#[test]
fn gpui_capture_requires_the_exact_pixel_scale() {
    let temp = tempfile::tempdir().unwrap();
    let name = Name::parse("gpui.welcome.a", &Apps::default()).unwrap();
    write_pair(temp.path(), &name, &gpui_capture_list(), 799, 380);
    assert!(crate::capture::read_scene(temp.path(), &name).is_err());
}

#[test]
fn gpui_capture_rejects_a_parent_after_its_child() {
    let list = gpui_capture_list().replacen("\"parent\": null", "\"parent\": 1", 1);
    assert!(
        ElementList::parse(&list)
            .unwrap_err()
            .to_string()
            .contains("parent")
    );
}
