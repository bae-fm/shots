//! Compare the ink of each visible label within a matched control.

use super::cover;
use super::ink::{Background, Inked};
use super::lines::{self, Breaks};
use super::{Entry, PictureSide, Warning};
use drawing::element_list::{Bounds, LabelText, Role};
use drawing::names::Platform;

/// Maps a board label's control-relative boxes into one picture.
struct LabelOn<'a, 'b> {
    ink: &'a Inked<'b>,
    side: PictureSide,
    entry: &'a Entry,
    bounds: Bounds,
    width_ratio: f64,
    height_ratio: f64,
}

impl LabelOn<'_, '_> {
    fn place(&self, rect: Bounds) -> Bounds {
        Bounds {
            x: self.bounds.x + rect.x * self.width_ratio,
            y: self.bounds.y + rect.y * self.height_ratio,
            width: rect.width * self.width_ratio,
            height: rect.height * self.height_ratio,
        }
    }

    fn read(&self, platform: Platform, label: &LabelText) -> Result<Vec<Bounds>, String> {
        let area = self.place(label.area);
        if self.ink.cuts(area) {
            return Err("its area is clipped or masked".into());
        }
        let list = self.ink.side.elements;
        if let Some(index) = cover::covering_area(platform, self.side, list, self.entry, area, 0.0)
        {
            return Err(format!("element {index} draws over its area"));
        }
        if list.iter().enumerate().any(|(index, element)| {
            (element.role == Role::Image || element.role.is_control())
                && area.inside(element.bounds).is_some()
                && cover::descends_from(list, index, self.entry.index)
        }) {
            return Err("another control or image shares its area".into());
        }
        let ink = lines::lines(
            self.ink,
            area,
            Background::TextColumns {
                entry: self.entry,
                platform,
            },
            label.size * self.height_ratio,
        )
        .map_err(|why| format!("its area {why}"))?;
        if ink.len() != label.lines.len() {
            return Err(format!(
                "its area has {} ink lines for {} board rows",
                ink.len(),
                label.lines.len()
            ));
        }
        let rows_match = ink.iter().zip(&label.lines).all(|(ink, row)| {
            let centre = ink.y + ink.height / 2.0;
            let row = self.place(*row);
            centre >= row.y && centre <= row.y + row.height
        });
        if !rows_match {
            return Err("an ink line falls outside its board row".into());
        }
        Ok(ink)
    }
}

pub(super) fn warn(
    platform: Platform,
    (board, b): (&Inked<'_>, &Entry),
    (shot, s): (&Inked<'_>, &Entry),
    labels: &[LabelText],
    warnings: &mut Vec<Warning>,
) {
    let board_box = board.side.elements[b.index].bounds;
    let shot_box = shot.side.elements[s.index].bounds;
    let on_board = LabelOn {
        ink: board,
        side: PictureSide::Board,
        entry: b,
        bounds: board_box,
        width_ratio: 1.0,
        height_ratio: 1.0,
    };
    let on_shot = LabelOn {
        ink: shot,
        side: PictureSide::Shot,
        entry: s,
        bounds: shot_box,
        width_ratio: shot_box.width / board_box.width,
        height_ratio: shot_box.height / board_box.height,
    };
    let measure = |label: &LabelText| -> Result<Option<Breaks>, String> {
        let board = on_board
            .read(platform, label)
            .map_err(|why| format!("on the board, {why}"))?;
        let shot = on_shot
            .read(platform, label)
            .map_err(|why| format!("in the shot, {why}"))?;
        Ok(lines::changed(&board, &shot, label.size))
    };
    for label in labels.iter().filter(|label| label.lines.len() > 1) {
        match measure(label) {
            Ok(Some(breaks)) => warnings.push(Warning::LineBreaks {
                entry: b.clone(),
                label: Some(label.words.clone()),
                breaks,
            }),
            Ok(None) => {}
            Err(why) => drawing::log::note(format_args!(
                "line breaks of “{}” not compared: {why}",
                label.words
            )),
        }
    }
}
