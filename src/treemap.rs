//! Places rectangles so that a larger file gets a larger one, and folders hold what is in them.

use eframe::egui::{Pos2, Rect, pos2, vec2};

use crate::tree::{Entry, Kind, State};

/// The height of the name of a folder.
pub const HEADER: f32 = 20.0;
/// Between a folder and what is in it.
const PADDING: f32 = 3.0;
/// Smaller sides are not worth drawing.
const SMALLEST: f32 = 3.0;
/// A folder gets a name when it is at least this large.
const NAMED: [f32; 2] = [64.0, 46.0];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub area: Rect,
    /// The cell of the folder that this one is in. The top ones have none.
    parent: Option<u32>,
    /// The number in the list of the folder.
    index: u32,
    pub depth: u8,
    pub folder: bool,
    /// What is in the folder is drawn over it.
    pub open: bool,
    pub kind: Kind,
    pub state: State,
}

#[derive(Default)]
pub struct Map {
    pub cells: Vec<Cell>,
}

impl Map {
    pub fn new(folder: &Entry, area: Rect) -> Self {
        let mut map = Self::default();
        map.fill(folder, area, None, 0);
        map
    }

    fn fill(&mut self, folder: &Entry, area: Rect, parent: Option<u32>, depth: u8) {
        for (index, area) in squarify(&folder.children, area).into_iter().enumerate() {
            let entry = &folder.children[index];
            let gap = if depth == 0 { 1.5 } else { 0.75 };
            let area = area.shrink(gap);
            if area.width() < SMALLEST || area.height() < SMALLEST {
                continue;
            }
            let named = area.width() >= NAMED[0] && area.height() >= NAMED[1];
            let open = entry.folder && named && !entry.children.is_empty() && depth < 40;
            let number = self.cells.len() as u32;
            self.cells.push(Cell {
                area,
                parent,
                index: index as u32,
                depth,
                folder: entry.folder,
                open,
                kind: entry.kind,
                state: entry.state,
            });
            if open {
                let inside = Rect::from_min_max(
                    area.min + vec2(PADDING, HEADER),
                    area.max - vec2(PADDING, PADDING),
                );
                self.fill(entry, inside, Some(number), depth + 1);
            }
        }
    }

    /// The smallest cell under the point. Cells are in order: a folder, then what is in it.
    pub fn under(&self, point: Pos2) -> Option<usize> {
        self.cells
            .iter()
            .rposition(|cell| cell.area.contains(point))
    }

    /// The place of a cell in the tree, counted from the folder of the map.
    pub fn path(&self, cell: usize) -> Vec<usize> {
        let mut path = Vec::new();
        let mut next = Some(cell as u32);
        while let Some(cell) = next.and_then(|number| self.cells.get(number as usize)) {
            path.push(cell.index as usize);
            next = cell.parent;
        }
        path.reverse();
        path
    }

    /// The cell of this place, or of the nearest folder around it that is drawn.
    pub fn find(&self, path: &[usize]) -> Option<usize> {
        let mut found = None;
        let mut depth = 0;
        for (number, cell) in self.cells.iter().enumerate() {
            if depth < path.len()
                && cell.depth as usize == depth
                && cell.parent == found.map(|number: usize| number as u32)
                && cell.index as usize == path[depth]
            {
                found = Some(number);
                depth += 1;
            }
        }
        found
    }
}

/// Splits the area between entries, the largest first, and keeps the parts close to squares. Stops
/// at parts that are too small to be seen, so there can be fewer parts than entries.
fn squarify(entries: &[Entry], area: Rect) -> Vec<Rect> {
    let mut parts = Vec::new();
    let total: u64 = entries.iter().map(|entry| entry.size).sum();
    if total == 0 || area.width() < SMALLEST || area.height() < SMALLEST {
        return parts;
    }
    // Points of the screen for one byte.
    let scale = f64::from(area.width()) * f64::from(area.height()) / total as f64;
    let size = |entry: &Entry| entry.size as f64 * scale;
    let mut room = area;
    let mut rest = entries;
    while let Some(first) = rest.first() {
        let side = f64::from(room.width().min(room.height()));
        if size(first) < 1.0 || side < 1.0 {
            break;
        }
        // Entries join the row while this makes the worst of them more like a square.
        let mut sum = 0.0;
        let mut worst = f64::INFINITY;
        let mut count = 0;
        for entry in rest {
            let smallest = size(entry);
            let new_sum = sum + smallest;
            let ratio = |size: f64| {
                let (long, thick) = (size * side / new_sum, new_sum / side);
                (long / thick).max(thick / long)
            };
            let new_worst = ratio(size(first)).max(ratio(smallest));
            if smallest <= 0.0 || new_worst > worst {
                break;
            }
            (sum, worst) = (new_sum, new_worst);
            count += 1;
        }
        let (row, others) = rest.split_at(count);
        rest = others;

        let thick = (sum / side) as f32;
        let wide = room.width() >= room.height();
        let mut start = if wide { room.top() } else { room.left() };
        for entry in row {
            let long = (size(entry) / sum * side) as f32;
            parts.push(if wide {
                Rect::from_min_size(pos2(room.left(), start), vec2(thick, long))
            } else {
                Rect::from_min_size(pos2(start, room.top()), vec2(long, thick))
            });
            start += long;
        }
        if wide {
            room.min.x += thick;
        } else {
            room.min.y += thick;
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::{file, folder, sample};

    const AREA: Rect = Rect {
        min: pos2(10.0, 20.0),
        max: pos2(610.0, 420.0),
    };

    #[test]
    fn parts_fill_the_area() {
        let sizes = [600, 600, 400, 300, 200, 200, 100, 0];
        let entries: Vec<_> = sizes.iter().map(|size| file("f", *size)).collect();
        let parts = squarify(&entries, AREA);
        assert_eq!(parts.len(), 7);
        for (part, size) in parts.iter().zip(sizes) {
            let expected = size as f32 / 2400.0 * AREA.area();
            assert!((part.area() - expected).abs() < 1.0, "{part:?}");
            assert!(AREA.expand(0.1).contains_rect(*part));
            let ratio = part.width() / part.height();
            assert!((0.3..3.4).contains(&ratio), "{ratio}");
        }
        for (index, one) in parts.iter().enumerate() {
            for other in &parts[index + 1..] {
                let common = one.intersect(*other);
                assert!(common.width() < 0.1 || common.height() < 0.1);
            }
        }
    }

    #[test]
    fn many_small_files_do_not_slow_down() {
        let mut entries = vec![file("large", 1 << 40)];
        entries.extend((0..200_000).map(|_| file("small", 1)));
        assert_eq!(squarify(&entries, AREA).len(), 1);
        assert!(squarify(&[file("empty", 0)], AREA).is_empty());
        assert!(squarify(&entries, Rect::from_min_size(AREA.min, vec2(0.0, 9.0))).is_empty());
    }

    #[test]
    fn finds_cells() {
        let root = sample();
        let map = Map::new(&root, AREA);
        for cell in 0..map.cells.len() {
            let path = map.path(cell);
            assert!(root.at(&path).is_some());
            assert_eq!(map.find(&path), Some(cell));
            if !map.cells[cell].open {
                assert_eq!(map.under(map.cells[cell].area.center()), Some(cell));
            }
        }
        // The name of a folder belongs to the folder itself.
        let films = &map.cells[0];
        assert!(films.open);
        assert_eq!(map.under(films.area.min + vec2(30.0, 5.0)), Some(0));
        assert_eq!(map.under(pos2(0.0, 0.0)), None);
    }

    #[test]
    fn cells_stay_inside_their_folders() {
        let mut deep = folder("deep", vec![file("a", 5000), file("b", 3000)]);
        for number in 0..30 {
            deep = folder("next", vec![deep, file("c", 100 + number)]);
        }
        deep.finish();
        let map = Map::new(&deep, AREA);
        assert!(map.cells.len() > 5);
        for cell in &map.cells {
            if let Some(parent) = cell.parent {
                let parent = &map.cells[parent as usize];
                assert!(parent.open && parent.area.contains_rect(cell.area));
            }
        }
    }
}
