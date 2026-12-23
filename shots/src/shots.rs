//! What a capture wrote for one shot: the PNG and the element list beside it
//! (`drawing::element_list`).

use drawing::element_list::{ElementList, ListError};
use drawing::names::Name;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ShotError {
    #[error(transparent)]
    List(#[from] ListError),
    /// Why `Picture::load` read no picture.
    #[error("{0}")]
    Picture(String),
}

/// One shot: its element list and its picture.
#[derive(Debug)]
pub(crate) struct Shot {
    pub(crate) list: ElementList,
    pub(crate) picture: Picture,
}

impl Shot {
    /// Reads the files `name` wrote into `dir`.
    pub(crate) fn load(dir: &Path, name: &Name) -> Result<Self, ShotError> {
        let list = ElementList::load(&dir.join(name.file_name("json")))?;
        let picture =
            Picture::load(&dir.join(name.file_name("png"))).map_err(ShotError::Picture)?;
        Ok(Self { list, picture })
    }

    /// What is inconsistent in the shot named `name`: the list names another
    /// board or platform, or the picture is not the list's size at its scale.
    pub(crate) fn problems(&self, name: &Name) -> Vec<String> {
        let mut problems = Vec::new();
        let list = &self.list;
        if list.board != name.to_string() {
            problems.push(format!("its element list names the board {}", list.board));
        }
        if list.platform != name.platform() {
            problems.push("its element list names another platform".to_string());
        }
        let wide = (list.size.width * list.scale).round();
        let high = (list.size.height * list.scale).round();
        let tolerance = crate::backend::of(name.platform())
            .allowances()
            .picture_pixels;
        if (wide - f64::from(self.picture.width)).abs() > tolerance
            || (high - f64::from(self.picture.height)).abs() > tolerance
        {
            problems.push(format!(
                "its picture is {}x{} pixels, not the list's {wide}x{high}",
                self.picture.width, self.picture.height
            ));
        }
        if self.picture.pixels.len()
            != self.picture.width as usize * self.picture.height as usize * 4
        {
            problems.push("its picture holds the wrong number of pixels".to_string());
        }
        problems
    }
}

/// A decoded PNG: 8-bit RGBA, row by row from the top-left.
#[derive(Debug)]
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
}

impl Picture {
    /// The picture in the PNG file at <path>.
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Self::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, image::ImageError> {
        let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.to_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
        })
    }
}

#[cfg(test)]
#[path = "shots_tests.rs"]
pub(crate) mod tests;
