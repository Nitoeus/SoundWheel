//! Splits the lists into wheel pages.

use crate::model::{AppSettings, Board, MAX_WHEEL_SLICES, Sound};

/// The smallest number of slices drawn; missing ones are shown empty.
pub const MIN_SLICES: usize = 4;

/// One page of the wheel, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct WheelPage {
    pub board_id: String,
    /// List name (with page number when the list needs several pages).
    pub title: String,
    pub icon: Option<String>,
    pub slices: Vec<Option<WheelSlice>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WheelSlice {
    pub sound_id: String,
    pub name: String,
    pub icon: Option<String>,
}

impl From<&Sound> for WheelSlice {
    fn from(s: &Sound) -> Self {
        Self {
            sound_id: s.id.clone(),
            name: s.name.clone(),
            icon: s.icon.clone(),
        }
    }
}

/// The lists marked for the wheel, or all of them when none is marked.
fn wheel_boards(boards: &[Board]) -> Vec<&Board> {
    let shown: Vec<_> = boards.iter().filter(|b| b.show_on_wheel).collect();
    if shown.is_empty() {
        boards.iter().collect()
    } else {
        shown
    }
}

pub fn build_pages(settings: &AppSettings) -> Vec<WheelPage> {
    let mut pages = Vec::new();
    for board in wheel_boards(&settings.boards) {
        let count = board.sounds.len().div_ceil(MAX_WHEEL_SLICES).max(1);
        for page in 0..count {
            let on_page = board
                .sounds
                .iter()
                .skip(page * MAX_WHEEL_SLICES)
                .take(MAX_WHEEL_SLICES);
            let mut slices: Vec<_> = on_page.map(|s| Some(WheelSlice::from(s))).collect();
            slices.resize(slices.len().max(MIN_SLICES), None);
            let title = if count > 1 {
                format!("{} ({}/{count})", board.name, page + 1)
            } else {
                board.name.clone()
            };
            pages.push(WheelPage {
                board_id: board.id.clone(),
                title,
                icon: board.icon.clone(),
                slices,
            });
        }
    }
    pages
}

/// The first page of the selected list.
pub fn initial_page(settings: &AppSettings, pages: &[WheelPage]) -> usize {
    let selected = settings.selected_board_id.as_ref();
    pages
        .iter()
        .position(|p| Some(&p.board_id) == selected)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(name: &str, sounds: usize, show_on_wheel: bool) -> Board {
        let sound = |i| Sound {
            name: format!("s{i}"),
            ..Default::default()
        };
        let sounds = (0..sounds).map(sound).collect();
        Board {
            name: name.into(),
            show_on_wheel,
            sounds,
            ..Default::default()
        }
    }

    fn settings(boards: Vec<Board>) -> AppSettings {
        AppSettings {
            boards,
            ..Default::default()
        }
    }

    #[test]
    fn long_lists_become_several_pages() {
        let pages = build_pages(&settings(vec![board("A", 25, true)]));
        assert_eq!(
            pages.iter().map(|p| p.slices.len()).collect::<Vec<_>>(),
            [12, 12, 4]
        );
        assert_eq!(pages[2].slices.iter().flatten().count(), 1);
        assert_eq!(pages[1].title, "A (2/3)");
    }

    #[test]
    fn hidden_lists_are_skipped_unless_all_are_hidden() {
        let mut s = settings(vec![board("A", 1, false), board("B", 1, true)]);
        assert_eq!(build_pages(&s).len(), 1);
        s.boards[1].show_on_wheel = false;
        assert_eq!(build_pages(&s).len(), 2);
    }

    #[test]
    fn opens_on_the_selected_list() {
        let mut s = settings(vec![board("A", 13, true), board("B", 1, true)]);
        s.selected_board_id = Some(s.boards[1].id.clone());
        assert_eq!(initial_page(&s, &build_pages(&s)), 2);
    }
}
