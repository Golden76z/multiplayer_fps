//! Maze map format. Stored as RON with rows-as-strings for human/editor editing:
//! `#` = wall, `.` = floor, `S` = spawn. See PLAN.md "Map format".

use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Floor,
    Wall,
    Spawn,
}

impl Cell {
    pub fn from_char(c: char) -> Cell {
        match c {
            '#' => Cell::Wall,
            'S' => Cell::Spawn,
            _ => Cell::Floor,
        }
    }

    pub fn to_char(self) -> char {
        match self {
            Cell::Wall => '#',
            Cell::Spawn => 'S',
            Cell::Floor => '.',
        }
    }

    /// Whether a player can stand/move on this cell.
    pub fn walkable(self) -> bool {
        !matches!(self, Cell::Wall)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapFile {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// One string per row; each string is `width` chars long.
    pub rows: Vec<String>,
}

impl MapFile {
    /// Build a map from explicit row strings, validating rectangular shape.
    pub fn from_rows(name: impl Into<String>, rows: Vec<String>) -> Result<MapFile, String> {
        if rows.is_empty() {
            return Err("map has no rows".into());
        }
        let width = rows[0].chars().count() as u32;
        if width == 0 {
            return Err("map rows are empty".into());
        }
        for (i, r) in rows.iter().enumerate() {
            if r.chars().count() as u32 != width {
                return Err(format!("row {i} length != width {width}"));
            }
        }
        let height = rows.len() as u32;
        Ok(MapFile {
            name: name.into(),
            width,
            height,
            rows,
        })
    }

    pub fn cell(&self, col: u32, row: u32) -> Cell {
        if col >= self.width || row >= self.height {
            return Cell::Wall; // out of bounds is solid
        }
        let ch = self.rows[row as usize]
            .chars()
            .nth(col as usize)
            .unwrap_or('#');
        Cell::from_char(ch)
    }

    /// All spawn cells, in (col, row) grid coordinates.
    pub fn spawns(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        for (r, row) in self.rows.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                if Cell::from_char(ch) == Cell::Spawn {
                    out.push((c as u32, r as u32));
                }
            }
        }
        out
    }

    /// True if every border cell is a wall (no open edge). Used by the editor.
    pub fn fully_enclosed(&self) -> bool {
        let w = self.width;
        let h = self.height;
        for c in 0..w {
            if self.cell(c, 0).walkable() || self.cell(c, h - 1).walkable() {
                return false;
            }
        }
        for r in 0..h {
            if self.cell(0, r).walkable() || self.cell(w - 1, r).walkable() {
                return false;
            }
        }
        true
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(s: &str) -> Result<MapFile, ron::error::SpannedError> {
        ron::from_str(s)
    }
}
