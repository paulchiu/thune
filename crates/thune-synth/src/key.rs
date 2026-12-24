//! Where every key sits on the board. Position and width give each key its own sound.

use std::fmt;

/// Centre in key units from the left edge, row from -1 (function keys) to 4 (space), width in key units.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub x: f64,
    pub row: f64,
    pub width: f64,
}

/// One key on the board.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(u8);

/// Never says which key, so a log line or a panic can't reveal what was typed.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    pub const COUNT: usize = LAYOUT.len();

    /// Every key, in a fixed order.
    pub fn all() -> impl ExactSizeIterator<Item = Key> {
        (0..LAYOUT.len() as u8).map(Key)
    }

    /// Looks a key up by its name, such as `f`, `space` or `rshift`.
    pub fn named(name: &str) -> Option<Key> {
        Key::all().find(|key| key.name() == name)
    }

    /// Position in [`Key::all`], for indexing a table of sounds.
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub(crate) fn name(self) -> &'static str {
        LAYOUT[self.index()].0
    }

    pub(crate) fn place(self) -> Place {
        let (_, x, row, width) = LAYOUT[self.index()];
        Place { x, row, width }
    }
}

type Entry = (&'static str, f64, f64, f64);

#[rustfmt::skip]
const LAYOUT: [Entry; 111] = [
    ("`", 0.5, 0.0, 1.0), ("1", 1.5, 0.0, 1.0), ("2", 2.5, 0.0, 1.0), ("3", 3.5, 0.0, 1.0),
    ("4", 4.5, 0.0, 1.0), ("5", 5.5, 0.0, 1.0), ("6", 6.5, 0.0, 1.0), ("7", 7.5, 0.0, 1.0),
    ("8", 8.5, 0.0, 1.0), ("9", 9.5, 0.0, 1.0), ("0", 10.5, 0.0, 1.0), ("-", 11.5, 0.0, 1.0),
    ("=", 12.5, 0.0, 1.0), ("backspace", 14.0, 0.0, 2.0),

    ("tab", 0.75, 1.0, 1.5), ("q", 2.0, 1.0, 1.0), ("w", 3.0, 1.0, 1.0), ("e", 4.0, 1.0, 1.0),
    ("r", 5.0, 1.0, 1.0), ("t", 6.0, 1.0, 1.0), ("y", 7.0, 1.0, 1.0), ("u", 8.0, 1.0, 1.0),
    ("i", 9.0, 1.0, 1.0), ("o", 10.0, 1.0, 1.0), ("p", 11.0, 1.0, 1.0), ("[", 12.0, 1.0, 1.0),
    ("]", 13.0, 1.0, 1.0), ("\\", 14.25, 1.0, 1.5),

    ("caps", 0.9, 2.0, 1.75), ("a", 2.25, 2.0, 1.0), ("s", 3.25, 2.0, 1.0), ("d", 4.25, 2.0, 1.0),
    ("f", 5.25, 2.0, 1.0), ("g", 6.25, 2.0, 1.0), ("h", 7.25, 2.0, 1.0), ("j", 8.25, 2.0, 1.0),
    ("k", 9.25, 2.0, 1.0), ("l", 10.25, 2.0, 1.0), (";", 11.25, 2.0, 1.0), ("'", 12.25, 2.0, 1.0),
    ("enter", 13.9, 2.0, 2.25),

    ("shift", 1.1, 3.0, 2.25), ("z", 2.75, 3.0, 1.0), ("x", 3.75, 3.0, 1.0), ("c", 4.75, 3.0, 1.0),
    ("v", 5.75, 3.0, 1.0), ("b", 6.75, 3.0, 1.0), ("n", 7.75, 3.0, 1.0), ("m", 8.75, 3.0, 1.0),
    (",", 9.75, 3.0, 1.0), (".", 10.75, 3.0, 1.0), ("/", 11.75, 3.0, 1.0),
    ("rshift", 13.6, 3.0, 2.75),

    ("space", 6.9, 4.0, 6.25),

    // Everything below is outside the prototype, on the same grid.
    ("escape", 0.5, -1.0, 1.0),
    ("f1", 1.75, -1.0, 1.0), ("f2", 2.75, -1.0, 1.0), ("f3", 3.75, -1.0, 1.0), ("f4", 4.75, -1.0, 1.0), ("f5", 5.75, -1.0, 1.0), ("f6", 6.75, -1.0, 1.0),
    ("f7", 7.75, -1.0, 1.0), ("f8", 8.75, -1.0, 1.0), ("f9", 9.75, -1.0, 1.0), ("f10", 10.75, -1.0, 1.0), ("f11", 11.75, -1.0, 1.0), ("f12", 12.75, -1.0, 1.0),
    ("fn", 0.5, 4.0, 1.0), ("control", 1.5, 4.0, 1.0), ("option", 2.5, 4.0, 1.0),
    ("command", 3.2, 4.0, 1.25), ("rcommand", 10.65, 4.0, 1.25), ("roption", 11.8, 4.0, 1.0),
    ("rcontrol", 12.6, 4.0, 1.0), ("section", 1.75, 3.0, 1.0),
    ("left", 13.0, 4.0, 1.0), ("up", 14.0, 3.75, 1.0), ("down", 14.0, 4.25, 1.0), ("right", 15.0, 4.0, 1.0),
    ("f13", 16.5, -1.0, 1.0), ("f14", 17.5, -1.0, 1.0), ("f15", 18.5, -1.0, 1.0),
    ("insert", 16.5, 0.0, 1.0), ("home", 17.5, 0.0, 1.0), ("pageup", 18.5, 0.0, 1.0),
    ("delete", 16.5, 1.0, 1.0), ("end", 17.5, 1.0, 1.0), ("pagedown", 18.5, 1.0, 1.0),
    ("f16", 20.0, -1.0, 1.0), ("f17", 21.0, -1.0, 1.0), ("f18", 22.0, -1.0, 1.0), ("f19", 23.0, -1.0, 1.0),
    ("f20", 24.0, -1.0, 1.0),
    ("clear", 20.0, 0.0, 1.0), ("pad=", 21.0, 0.0, 1.0), ("pad/", 22.0, 0.0, 1.0), ("pad*", 23.0, 0.0, 1.0),
    ("pad7", 20.0, 1.0, 1.0), ("pad8", 21.0, 1.0, 1.0), ("pad9", 22.0, 1.0, 1.0), ("pad-", 23.0, 1.0, 1.0),
    ("pad4", 20.0, 2.0, 1.0), ("pad5", 21.0, 2.0, 1.0), ("pad6", 22.0, 2.0, 1.0), ("pad+", 23.0, 2.0, 1.0),
    ("pad1", 20.0, 3.0, 1.0), ("pad2", 21.0, 3.0, 1.0), ("pad3", 22.0, 3.0, 1.0),
    ("pad0", 20.5, 4.0, 2.0), ("pad.", 22.0, 4.0, 1.0), ("padenter", 23.0, 3.5, 1.0),
];
