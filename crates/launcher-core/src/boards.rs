//! Boards: hand-arranged views. A board holds titled fields that sit on a
//! grid; each field is a small grid of cover slots, and every slot can hold
//! a game or stay empty (a gap). The same game may sit in several fields and
//! boards. A board is stored as one JSON document and saved as a whole.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::model::Status;

/// Largest field, in cover slots.
/// Wider fields than the window scroll sideways.
pub const MAX_FIELD_COLS: u32 = 60;
pub const MAX_FIELD_ROWS: u32 = 8;
/// Highest field, in px: the most rows with covers half as high again.
pub const MAX_FIELD_HEIGHT: u32 = 2880;
/// Size of a grid step in px.
pub const GRID_STEP: u32 = 24;
/// How far a field may sit from the board origin, in grid steps.
pub const MAX_BOARD_CELL: u32 = 400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub fields: Vec<BoardField>,
    #[serde(default)]
    pub background: Option<BoardBackground>,
    /// Whether the background shows the picture of the game under the pointer.
    #[serde(default = "yes")]
    pub follow_game: bool,
}

fn yes() -> bool {
    true
}

/// Built-in backgrounds, drawn by the app itself (no image files).
pub const BACKGROUND_PRESETS: &[&str] = &[
    "aurora",
    "nebula",
    "sunset",
    "drift",
    "synthwave",
    "peaks",
    "ocean",
];

/// File types a board background may be.
pub const BACKGROUND_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "mp4", "webm"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardBackground {
    /// "preset" (value = preset name), "image" or "video" (value = file path
    /// inside the app's backgrounds folder).
    pub kind: String,
    pub value: String,
    /// Which part of a wide picture stays in view: "left", "center", "right".
    pub align: String,
    /// Darkening over the background, 0 to 85 percent, so text stays readable.
    pub dim: u8,
}

impl Default for BoardBackground {
    fn default() -> Self {
        Self {
            kind: "preset".into(),
            value: "aurora".into(),
            align: "center".into(),
            dim: 35,
        }
    }
}

/// Drops a background that names an unknown preset or a file type that is
/// not allowed, and keeps the rest within bounds.
pub fn normalize_background(bg: Option<BoardBackground>) -> Option<BoardBackground> {
    let mut bg = bg?;
    let ok = match bg.kind.as_str() {
        "preset" => BACKGROUND_PRESETS.contains(&bg.value.as_str()),
        "image" | "video" => {
            let ext = bg
                .value
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            BACKGROUND_EXTENSIONS.contains(&ext.as_str())
        }
        _ => false,
    };
    if !ok {
        return None;
    }
    if !["left", "center", "right"].contains(&bg.align.as_str()) {
        bg.align = "center".into();
    }
    bg.dim = bg.dim.min(85);
    Some(bg)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardField {
    /// Stable within its board; chosen by the frontend.
    pub id: String,
    pub title: String,
    /// Position on the board, in grid steps (the UI snaps to 24 px).
    pub x: u32,
    pub y: u32,
    /// Px beyond that grid step, for places between two steps.
    pub dx: u32,
    pub dy: u32,
    /// Size in cover slots.
    pub cols: u32,
    pub rows: u32,
    /// Height in px if it is more than the rows need, so that the
    /// field ends level with another one.
    pub height: Option<u32>,
    pub slots: Vec<BoardSlot>,
    /// Set: the field shows this collection's games by itself, in place of
    /// hand-placed slots.
    pub collection_id: Option<i64>,
    /// Set: the field shows all games with this status by itself.
    pub status: Option<Status>,
    pub style: FieldStyle,
    /// Colour of the border style as `#rrggbb`; `None` takes it from the covers.
    pub border_color: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldStyle {
    /// Frosted glass.
    Glass,
    /// Only title and covers.
    Bare,
    /// A coloured border.
    Border,
    /// Also what a style from a newer version becomes.
    #[default]
    #[serde(other)]
    Standard,
}

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Default for BoardField {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            x: 0,
            y: 0,
            dx: 0,
            dy: 0,
            cols: 4,
            rows: 1,
            height: None,
            slots: Vec::new(),
            collection_id: None,
            status: None,
            style: FieldStyle::Standard,
            border_color: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSlot {
    pub col: u32,
    pub row: u32,
    pub game_id: i64,
    /// `col` and `row` are the top left corner of a larger tile.
    #[serde(default)]
    pub size: TileSize,
    /// Not empty: the tile is a switcher that goes through `game_id` and
    /// then these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<i64>,
    /// How a switcher shows its games.
    #[serde(default, skip_serializing_if = "Flow::is_single")]
    pub flow: Flow,
    /// Columns and rows of a band with [`TileSize::Custom`], else 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cols: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rows: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Flow {
    /// A band of covers that runs sideways.
    Horizontal,
    /// The same, running upwards.
    Vertical,
    /// One game after the other. Also what a value from a newer version becomes.
    #[default]
    #[serde(other)]
    Single,
}

impl Flow {
    fn is_single(&self) -> bool {
        *self == Flow::Single
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TileSize {
    Big,
    Banner,
    /// Only for a horizontal band.
    Strip,
    /// Only for a vertical band.
    Tower,
    /// Only for bands: pulled to `cols` and `rows` of the slot.
    Custom,
    /// Also what a size from a newer version becomes.
    #[default]
    #[serde(other)]
    Normal,
}

impl TileSize {
    /// Columns and rows it takes; a custom one has its own.
    fn span(self) -> (u32, u32) {
        match self {
            TileSize::Normal | TileSize::Custom => (1, 1),
            TileSize::Big => (2, 2),
            TileSize::Banner => (3, 1),
            TileSize::Strip => (5, 1),
            TileSize::Tower => (1, 3),
        }
    }
}

impl BoardSlot {
    fn games(&self) -> impl Iterator<Item = i64> {
        std::iter::once(self.game_id).chain(self.others.iter().copied())
    }

    fn cells(&self) -> impl Iterator<Item = (u32, u32)> + use<> {
        let (col, row) = (self.col, self.row);
        let (cols, rows) = match self.size {
            TileSize::Custom => (self.cols, self.rows),
            size => size.span(),
        };
        (0..rows).flat_map(move |r| (0..cols).map(move |c| (col + c, row + r)))
    }

    /// Drops games that are gone or listed twice; the next one of a switcher
    /// moves up. Only a switcher can be a band. False if none is left.
    fn keep_games(&mut self, exists: impl Fn(i64) -> bool) -> bool {
        let mut seen = HashSet::new();
        let mut games = std::iter::once(self.game_id)
            .chain(std::mem::take(&mut self.others))
            .filter(|&g| exists(g) && seen.insert(g));
        let Some(first) = games.next() else {
            return false;
        };
        let others = games.collect();
        self.game_id = first;
        self.others = others;
        if self.others.is_empty() {
            self.flow = Flow::Single;
        }
        if matches!(
            (self.size, self.flow),
            (TileSize::Strip, Flow::Single | Flow::Vertical)
                | (TileSize::Tower, Flow::Single | Flow::Horizontal)
        ) {
            self.size = TileSize::Normal;
        }
        if self.size == TileSize::Custom
            && (self.flow == Flow::Single
                || !(1..=MAX_FIELD_COLS).contains(&self.cols)
                || !(1..=MAX_FIELD_ROWS).contains(&self.rows))
        {
            self.size = TileSize::Normal;
        }
        if self.size != TileSize::Custom {
            (self.cols, self.rows) = (0, 0);
        }
        true
    }
}

/// What is stored in the database (everything but id and name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardLayout {
    pub fields: Vec<BoardField>,
    pub background: Option<BoardBackground>,
    pub follow_game: bool,
}

impl Default for BoardLayout {
    fn default() -> Self {
        Self {
            fields: Vec::new(),
            background: None,
            follow_game: true,
        }
    }
}

/// Cleans up a board coming from the UI or an older save: sizes within
/// bounds, unique field ids, slots inside their field, one tile per slot,
/// and only games that still exist. A large tile that sticks out or covers
/// another game gets the normal size, so no game is lost.
pub fn normalize_fields(
    fields: Vec<BoardField>,
    game_exists: impl Fn(i64) -> bool,
) -> Vec<BoardField> {
    let mut ids = HashSet::new();
    fields
        .into_iter()
        .enumerate()
        .map(|(i, mut f)| {
            f.title = f.title.trim().to_string();
            f.cols = f.cols.clamp(1, MAX_FIELD_COLS);
            f.rows = f.rows.clamp(1, MAX_FIELD_ROWS);
            f.height = f.height.filter(|h| (1..=MAX_FIELD_HEIGHT).contains(h));
            f.x = f.x.min(MAX_BOARD_CELL);
            f.y = f.y.min(MAX_BOARD_CELL);
            f.dx = f.dx.min(GRID_STEP - 1);
            f.dy = f.dy.min(GRID_STEP - 1);
            if f.id.trim().is_empty() || !ids.insert(f.id.clone()) {
                let mut n = i;
                while !ids.insert(format!("f{n}")) {
                    n += 1;
                }
                f.id = format!("f{n}");
            }
            f.border_color = f.border_color.filter(|c| is_color(c));
            if f.collection_id.is_some() {
                f.status = None;
            }
            if f.collection_id.is_some() || f.status.is_some() {
                f.slots.clear();
            }
            let mut taken = HashSet::new();
            f.slots.retain_mut(|s| {
                s.col < f.cols
                    && s.row < f.rows
                    && s.keep_games(&game_exists)
                    && taken.insert((s.col, s.row))
            });
            f.slots.sort_by_key(|s| (s.row, s.col));
            for s in &mut f.slots {
                let own = (s.col, s.row);
                let fits = s
                    .cells()
                    .all(|c| c == own || (c.0 < f.cols && c.1 < f.rows && !taken.contains(&c)));
                if fits {
                    taken.extend(s.cells());
                } else {
                    s.size = TileSize::Normal;
                    (s.cols, s.rows) = (0, 0);
                }
            }
            f
        })
        .collect()
}

/// Puts games that are `away` back into cleaned up `fields`, from the board as
/// it was `stored` before. Nobody saw them there, so nobody removed them.
pub fn keep_places(fields: &mut [BoardField], stored: &[BoardField], away: impl Fn(i64) -> bool) {
    for f in fields {
        if f.collection_id.is_some() || f.status.is_some() {
            continue;
        }
        let Some(before) = stored.iter().find(|b| b.id == f.id) else {
            continue;
        };
        for old in &before.slots {
            if !old.games().any(&away) {
                continue;
            }
            let mut seen = old.clone();
            let shown = seen.keep_games(|g| !away(g));
            if shown && let Some(slot) = f.slots.iter_mut().find(|s| **s == seen) {
                // Unchanged since.
                *slot = old.clone();
                continue;
            }
            let missing = old.games().filter(|&g| away(g));
            let changed = f
                .slots
                .iter_mut()
                .find(|s| s.games().any(|g| old.games().any(|o| o == g)));
            if let Some(slot) = changed {
                slot.others.extend(missing);
                continue;
            }
            let mut rest = old.clone();
            rest.keep_games(&away);
            let free = |s: &BoardSlot| {
                s.cells().all(|(col, row)| {
                    col < f.cols
                        && row < f.rows
                        && !f.slots.iter().any(|o| o.cells().any(|c| c == (col, row)))
                })
            };
            if !free(&rest) {
                rest.size = TileSize::Normal;
                (rest.cols, rest.rows) = (0, 0);
            }
            if free(&rest) {
                f.slots.push(rest);
            }
        }
        f.slots.sort_by_key(|s| (s.row, s.col));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(col: u32, row: u32, game_id: i64) -> BoardSlot {
        BoardSlot {
            col,
            row,
            game_id,
            ..Default::default()
        }
    }

    #[test]
    fn switchers_keep_only_games_that_exist() {
        let switcher = |col, game_id, others: &[i64]| BoardSlot {
            others: others.to_vec(),
            ..slot(col, 0, game_id)
        };
        let out = normalize_fields(
            vec![BoardField {
                cols: 5,
                slots: vec![
                    switcher(0, 1, &[2, 99, 1, 3, 2]),
                    switcher(1, 99, &[2, 3]),
                    switcher(2, 99, &[1]),
                    switcher(3, 99, &[99]),
                    slot(4, 0, 2),
                ],
                ..Default::default()
            }],
            |id| id != 99,
        );
        assert_eq!(
            out[0].slots,
            [
                switcher(0, 1, &[2, 3]),
                switcher(1, 2, &[3]),
                slot(2, 0, 1),
                slot(4, 0, 2),
            ]
        );
    }

    #[test]
    fn games_that_are_away_keep_their_places() {
        let away = |id| id >= 10;
        let field = |slots: Vec<BoardSlot>| BoardField {
            id: "f".into(),
            slots,
            ..Default::default()
        };
        let switcher = |col, game_id, others: &[i64]| BoardSlot {
            others: others.to_vec(),
            ..slot(col, 0, game_id)
        };
        let kept = |stored: &[BoardSlot], new: &[BoardSlot]| {
            let mut fields = vec![field(new.to_vec())];
            keep_places(&mut fields, &[field(stored.to_vec())], away);
            fields.remove(0).slots
        };
        // Alone, first in a switcher, and a switcher nobody is left of.
        let stored = [
            slot(0, 0, 10),
            switcher(1, 11, &[1, 2]),
            switcher(2, 12, &[13]),
        ];
        let seen = [switcher(1, 1, &[2])];
        assert_eq!(kept(&stored, &seen), stored);
        // The switcher moved and lost a game; the first place is taken.
        let changed = [slot(0, 0, 3), slot(3, 0, 2)];
        assert_eq!(
            kept(&stored, &changed),
            [slot(0, 0, 3), switcher(2, 12, &[13]), switcher(3, 2, &[11])]
        );
        // A tile that no longer fits as a whole gets smaller.
        let big = BoardSlot {
            size: TileSize::Banner,
            ..slot(0, 0, 10)
        };
        let next = [slot(1, 0, 1)];
        assert_eq!(kept(&[big], &next), [slot(0, 0, 10), slot(1, 0, 1)]);
    }

    #[test]
    fn only_switchers_are_bands() {
        let json = r#"[
            {"col":0,"row":0,"gameId":1,"others":[2],"size":"strip","flow":"horizontal"},
            {"col":0,"row":1,"gameId":1,"others":[2],"size":"tower","flow":"vertical"},
            {"col":1,"row":1,"gameId":1,"others":[99],"size":"strip","flow":"horizontal"},
            {"col":2,"row":1,"gameId":1,"others":[2],"size":"tower","flow":"zigzag"},
            {"col":3,"row":1,"gameId":1,"others":[2],"size":"tower","flow":"horizontal"}]"#;
        let out = normalize_fields(
            vec![BoardField {
                cols: 5,
                rows: 4,
                slots: serde_json::from_str(json).unwrap(),
                ..Default::default()
            }],
            |id| id != 99,
        );
        let kinds: Vec<_> = out[0].slots.iter().map(|s| (s.size, s.flow)).collect();
        assert_eq!(
            kinds,
            [
                (TileSize::Strip, Flow::Horizontal),
                (TileSize::Tower, Flow::Vertical),
                (TileSize::Normal, Flow::Single),
                (TileSize::Normal, Flow::Single),
                (TileSize::Normal, Flow::Horizontal),
            ]
        );
    }

    #[test]
    fn bands_can_have_a_size_of_their_own() {
        let json = r#"[
            {"col":0,"row":0,"gameId":1,"others":[2],"size":"custom","flow":"horizontal","cols":7,"rows":2},
            {"col":0,"row":2,"gameId":1,"others":[2],"size":"custom","flow":"horizontal","cols":9,"rows":1},
            {"col":1,"row":2,"gameId":1,"others":[2],"size":"custom","flow":"vertical","cols":4000000000,"rows":1},
            {"col":2,"row":2,"gameId":1,"others":[2],"size":"custom","flow":"vertical"},
            {"col":3,"row":2,"gameId":1,"size":"custom","cols":2,"rows":1},
            {"col":5,"row":2,"gameId":1,"others":[2],"size":"banner","flow":"horizontal","cols":2,"rows":1}]"#;
        let out = normalize_fields(
            vec![BoardField {
                cols: 8,
                rows: 3,
                slots: serde_json::from_str(json).unwrap(),
                ..Default::default()
            }],
            |_| true,
        );
        let sizes: Vec<_> = out[0]
            .slots
            .iter()
            .map(|s| (s.size, s.cols, s.rows, s.cells().count()))
            .collect();
        use TileSize::*;
        assert_eq!(
            sizes,
            [
                (Custom, 7, 2, 14),
                (Normal, 0, 0, 1),
                (Normal, 0, 0, 1),
                (Normal, 0, 0, 1),
                (Normal, 0, 0, 1),
                (Banner, 0, 0, 3),
            ]
        );
    }

    #[test]
    fn slots_without_other_games_are_stored_as_before() {
        assert_eq!(
            serde_json::to_string(&slot(1, 0, 7)).unwrap(),
            r#"{"col":1,"row":0,"gameId":7,"size":"normal"}"#
        );
    }

    #[test]
    fn large_tiles_never_overlap_or_stick_out() {
        let sized = |col, row, game_id, size| BoardSlot {
            size,
            ..slot(col, row, game_id)
        };
        let field = |slots| BoardField {
            cols: 5,
            rows: 2,
            slots,
            ..Default::default()
        };
        let sizes = |slots| {
            let out = normalize_fields(vec![field(slots)], |_| true);
            let slots = &out[0].slots;
            let mut cells: Vec<_> = slots.iter().flat_map(|s| s.cells()).collect();
            let count = cells.len();
            cells.sort();
            cells.dedup();
            assert_eq!(cells.len(), count, "overlap");
            assert!(cells.iter().all(|c| c.0 < 5 && c.1 < 2), "sticks out");
            slots
                .iter()
                .map(|s| (s.game_id, s.size))
                .collect::<Vec<_>>()
        };
        use TileSize::*;
        assert_eq!(
            sizes(vec![
                sized(2, 1, 3, Banner),
                sized(0, 0, 1, Big),
                sized(2, 0, 2, Banner)
            ]),
            [(1, Big), (2, Banner), (3, Banner)]
        );
        // No room at the edge.
        assert_eq!(
            sizes(vec![sized(3, 0, 1, Banner), sized(0, 1, 2, Big)]),
            [(1, Normal), (2, Normal)]
        );
        // Another game is in the way, also one that comes later.
        assert_eq!(
            sizes(vec![sized(0, 0, 1, Big), slot(1, 1, 2)]),
            [(1, Normal), (2, Normal)]
        );
        // Two large ones that would share a cell: the first keeps its size.
        assert_eq!(
            sizes(vec![sized(1, 0, 1, Big), sized(0, 1, 2, Banner)]),
            [(1, Big), (2, Normal)]
        );
    }

    #[test]
    fn slots_without_or_with_unknown_size_are_normal() {
        let json = r#"[{"col":0,"row":0,"gameId":1},{"col":1,"row":0,"gameId":2,"size":"huge"},{"col":2,"row":0,"gameId":2,"size":"banner"}]"#;
        let slots: Vec<BoardSlot> = serde_json::from_str(json).unwrap();
        let sizes: Vec<_> = slots.iter().map(|s| s.size).collect();
        assert_eq!(
            sizes,
            [TileSize::Normal, TileSize::Normal, TileSize::Banner]
        );
    }

    #[test]
    fn field_height_is_optional_and_bounded() {
        let json = r#"[{"id":"a"},{"id":"b","height":1032},{"id":"c","height":5000}]"#;
        let fields: Vec<BoardField> = serde_json::from_str(json).unwrap();
        let heights: Vec<_> = normalize_fields(fields, |_| true)
            .iter()
            .map(|f| f.height)
            .collect();
        assert_eq!(heights, [None, Some(1032), None]);
    }

    #[test]
    fn fields_can_sit_between_grid_steps() {
        let json = r#"[{"id":"a","x":2},{"id":"b","x":17,"dx":12,"dy":99}]"#;
        let fields: Vec<BoardField> = serde_json::from_str(json).unwrap();
        let places: Vec<_> = normalize_fields(fields, |_| true)
            .iter()
            .map(|f| (f.x, f.dx, f.dy))
            .collect();
        assert_eq!(places, [(2, 0, 0), (17, 12, 23)]);
    }

    #[test]
    fn fields_can_follow_a_status() {
        let json =
            r#"[{"id":"a","slots":[{"col":0,"row":0,"gameId":1}],"status":"playing"},{"id":"b"}]"#;
        let fields: Vec<BoardField> = serde_json::from_str(json).unwrap();
        let fields = normalize_fields(fields, |_| true);
        assert_eq!(fields[0].status, Some(Status::Playing));
        assert!(fields[0].slots.is_empty());
        assert_eq!(fields[1].status, None);
    }

    #[test]
    fn styles_fall_back_to_standard() {
        let json = r##"[{"id":"a"},{"id":"b","style":"glass"},{"id":"c","style":"neon","borderColor":"red;"},{"id":"d","style":"border","borderColor":"#ff8800"},{"id":"e","borderColor":"#ääx"}]"##;
        let fields: Vec<BoardField> = serde_json::from_str(json).unwrap();
        let fields = normalize_fields(fields, |_| true);
        let styles: Vec<_> = fields.iter().map(|f| f.style).collect();
        use FieldStyle::*;
        assert_eq!(styles, [Standard, Glass, Standard, Border, Standard]);
        let colors: Vec<_> = fields.iter().map(|f| f.border_color.as_deref()).collect();
        assert_eq!(colors, [None, None, None, Some("#ff8800"), None]);
    }

    #[test]
    fn normalizes_fields() {
        let fields = vec![
            BoardField {
                id: "a".into(),
                title: "  Mit Freunden ".into(),
                cols: 3,
                rows: 1,
                slots: vec![
                    slot(0, 0, 1),
                    slot(2, 0, 2),
                    slot(3, 0, 1),
                    slot(0, 1, 1),
                    slot(0, 0, 3),
                    slot(1, 0, 99),
                ],
                ..Default::default()
            },
            BoardField {
                id: "a".into(),
                cols: 0,
                rows: 50,
                x: 9999,
                slots: vec![slot(0, 0, 1)],
                ..Default::default()
            },
        ];
        let out = normalize_fields(fields, |id| id != 99);
        assert_eq!(out[0].title, "Mit Freunden");
        // Outside the field, a second game in the same slot and a deleted game are gone.
        assert_eq!(out[0].slots, vec![slot(0, 0, 1), slot(2, 0, 2)]);
        assert_ne!(out[1].id, "a");
        assert_eq!(
            (out[1].cols, out[1].rows, out[1].x),
            (1, MAX_FIELD_ROWS, MAX_BOARD_CELL)
        );
        // The same game may sit in several fields.
        assert_eq!(out[1].slots, vec![slot(0, 0, 1)]);
    }

    #[test]
    fn collection_fields_have_no_slots() {
        let out = normalize_fields(
            vec![BoardField {
                collection_id: Some(3),
                slots: vec![slot(0, 0, 1)],
                ..Default::default()
            }],
            |_| true,
        );
        assert_eq!(out[0].collection_id, Some(3));
        assert!(out[0].slots.is_empty());
    }

    #[test]
    fn backgrounds_are_checked() {
        let bg = |kind: &str, value: &str| {
            Some(BoardBackground {
                kind: kind.into(),
                value: value.into(),
                align: "sideways".into(),
                dim: 200,
            })
        };
        let ok = normalize_background(bg("preset", "aurora")).unwrap();
        assert_eq!((ok.align.as_str(), ok.dim), ("center", 85));
        assert!(normalize_background(bg("preset", "nope")).is_none());
        assert!(normalize_background(bg("video", r"C:\x\bg.webm")).is_some());
        assert!(normalize_background(bg("image", r"C:\x\run.exe")).is_none());
        assert!(normalize_background(None).is_none());
    }

    #[test]
    fn layout_tolerates_missing_fields() {
        let l: BoardLayout =
            serde_json::from_str(r#"{"fields":[{"id":"x","title":"T"}]}"#).unwrap();
        assert_eq!((l.fields[0].cols, l.fields[0].rows), (4, 1));
        assert!(l.fields[0].slots.is_empty());
        let l: BoardLayout = serde_json::from_str("{}").unwrap();
        assert!(l.fields.is_empty());
    }

    #[test]
    fn background_follows_the_game_unless_turned_off() {
        let old: BoardLayout = serde_json::from_str(r#"{"fields":[]}"#).unwrap();
        assert!(old.follow_game);
        assert!(BoardLayout::default().follow_game);
        let off: BoardLayout = serde_json::from_str(r#"{"followGame":false}"#).unwrap();
        assert!(!off.follow_game);
    }
}
