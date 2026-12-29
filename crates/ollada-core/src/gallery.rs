//! The images of a folder: their order, the one on screen and the ones selected in the grid.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// An image file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
}

/// What the images are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Name,
    Modified,
    Size,
}

impl SortKey {
    pub const ALL: [SortKey; 3] = [SortKey::Name, SortKey::Modified, SortKey::Size];
}

/// The order of the images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sorting {
    pub key: SortKey,
    pub descending: bool,
}

impl Sorting {
    fn compare(self, a: &Item, b: &Item) -> Ordering {
        let order = match self.key {
            SortKey::Name => Ordering::Equal,
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Size => a.bytes.cmp(&b.bytes),
        }
        .then_with(|| natural(&a.name, &b.name))
        .then_with(|| a.path.cmp(&b.path));
        match self.descending {
            true => order.reverse(),
            false => order,
        }
    }
}

/// Compares names as people do: `IMG_9` before `IMG_10`, whatever the case.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else {
            return a.len().cmp(&b.len());
        };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (number_a, rest_a) = digits(a);
            let (number_b, rest_b) = digits(b);
            // Without the zeros in front, the longest number is the largest.
            let order = number_a
                .len()
                .cmp(&number_b.len())
                .then_with(|| number_a.cmp(number_b));
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (rest_a, rest_b);
            continue;
        }
        let order = x.to_lowercase().cmp(y.to_lowercase());
        if order != Ordering::Equal {
            return order;
        }
        (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
    }
}

/// The number at the start of `text`, without the zeros in front, and what follows.
fn digits(text: &str) -> (&str, &str) {
    let end = text
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(text.len());
    (text[..end].trim_start_matches('0'), &text[end..])
}

/// The images of a folder. The one on screen and the selected ones are kept by path, so they
/// survive a new order and a folder that changes.
#[derive(Debug, Clone, Default)]
pub struct Gallery {
    items: Vec<Item>,
    sorting: Sorting,
    current: usize,
    selected: BTreeSet<PathBuf>,
    /// Where a selection with Shift starts.
    anchor: Option<PathBuf>,
}

impl Gallery {
    pub fn new(items: Vec<Item>, sorting: Sorting) -> Self {
        let mut gallery = Self {
            items,
            sorting,
            ..Self::default()
        };
        gallery.sort();
        // Sorting keeps the current one, which until now is only the first that was read.
        gallery.current = 0;
        gallery
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn sorting(&self) -> Sorting {
        self.sorting
    }

    pub fn index(&self) -> usize {
        self.current
    }

    /// The image on screen, `None` in a folder without images.
    pub fn current(&self) -> Option<&Item> {
        self.items.get(self.current)
    }

    pub fn find(&self, path: &Path) -> Option<usize> {
        self.items.iter().position(|item| item.path == path)
    }

    /// Shows an image. `false` when it is not here.
    pub fn show(&mut self, path: &Path) -> bool {
        let found = self.find(path);
        if let Some(index) = found {
            self.current = index;
        }
        found.is_some()
    }

    pub fn show_index(&mut self, index: usize) {
        self.current = index.min(self.items.len().saturating_sub(1));
    }

    /// The image `by` places away, `None` past the ends unless it `wraps`.
    pub fn neighbor(&self, by: isize, wraps: bool) -> Option<usize> {
        let count = isize::try_from(self.items.len()).ok().filter(|n| *n > 0)?;
        let index = self.current as isize + by;
        match wraps {
            true => Some(index.rem_euclid(count) as usize),
            false => (0..count).contains(&index).then_some(index as usize),
        }
    }

    pub fn set_sorting(&mut self, sorting: Sorting) {
        self.sorting = sorting;
        self.sort();
    }

    fn sort(&mut self) {
        let current = self.current().map(|item| item.path.clone());
        let sorting = self.sorting;
        self.items.sort_by(|a, b| sorting.compare(a, b));
        if let Some(path) = current {
            self.show(&path);
        }
    }

    /// The folder was read again. When the image on screen is gone, the next one takes its place.
    pub fn refresh(&mut self, items: Vec<Item>) {
        let old = std::mem::take(&mut self.items);
        let position = self.current;
        self.items = items;
        self.items.sort_by(|a, b| self.sorting.compare(a, b));
        let after = old.iter().skip(position);
        let before = old.iter().take(position).rev();
        self.current = after
            .chain(before)
            .find_map(|item| self.find(&item.path))
            .unwrap_or(0);
        let found: BTreeSet<PathBuf> = self.items.iter().map(|item| item.path.clone()).collect();
        self.selected.retain(|path| found.contains(path));
    }

    /// Takes images out, as when they go to the trash.
    pub fn remove(&mut self, paths: &[PathBuf]) {
        let left = self
            .items
            .iter()
            .filter(|item| !paths.contains(&item.path))
            .cloned()
            .collect();
        self.refresh(left);
    }

    /// Puts an image in its place, or updates it.
    pub fn insert(&mut self, item: Item) {
        let mut items = self.items.clone();
        items.retain(|other| other.path != item.path);
        items.push(item);
        self.refresh(items);
    }

    pub fn selected(&self) -> &BTreeSet<PathBuf> {
        &self.selected
    }

    pub fn is_selected(&self, path: &Path) -> bool {
        self.selected.contains(path)
    }

    /// Selects only this image, and shows it when the grid closes.
    pub fn select_only(&mut self, index: usize) {
        self.selected.clear();
        self.toggle(index);
    }

    /// Adds an image to the selection, or takes it out.
    pub fn toggle(&mut self, index: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        self.current = index;
        self.anchor = Some(item.path.clone());
        if !self.selected.remove(&item.path) {
            self.selected.insert(item.path.clone());
        }
    }

    /// Selects from the last image chosen to this one.
    pub fn extend_to(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        let start = self
            .anchor
            .as_deref()
            .and_then(|path| self.find(path))
            .unwrap_or(self.current);
        let range = start.min(index)..=start.max(index);
        self.selected = self.items[range]
            .iter()
            .map(|item| item.path.clone())
            .collect();
        self.anchor = Some(self.items[start].path.clone());
        self.current = index;
    }

    pub fn select_all(&mut self) {
        self.selected = self.items.iter().map(|item| item.path.clone()).collect();
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    /// The bytes of the selected images, or of all of them when none is.
    pub fn bytes(&self) -> u64 {
        self.items
            .iter()
            .filter(|item| self.selected.is_empty() || self.selected.contains(&item.path))
            .map(|item| item.bytes)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn item(name: &str, bytes: u64) -> Item {
        Item {
            path: PathBuf::from("/photos").join(name),
            name: name.into(),
            bytes,
            modified: None,
        }
    }

    fn gallery(names: &[&str]) -> Gallery {
        let items = names.iter().map(|name| item(name, 1)).collect();
        Gallery::new(items, Sorting::default())
    }

    fn names(gallery: &Gallery) -> Vec<&str> {
        gallery.items().iter().map(|i| i.name.as_str()).collect()
    }

    fn shown(gallery: &Gallery) -> &str {
        gallery.current().map_or("", |item| item.name.as_str())
    }

    #[test]
    fn a_folder_opens_at_its_first_image() {
        // The disk gives the files in any order.
        let items = vec![item("c.jpg", 1), item("a.jpg", 1), item("b.jpg", 1)];
        let gallery = Gallery::new(items, Sorting::default());
        assert_eq!(gallery.index(), 0);
        assert_eq!(
            gallery.current().map(|item| item.name.as_str()),
            Some("a.jpg")
        );
    }

    #[test]
    fn numbers_sort_by_their_value() {
        let sorted = gallery(&["IMG_10.jpg", "img_9.jpg", "IMG_010b.jpg", "a.jpg"]);
        assert_eq!(
            names(&sorted),
            ["a.jpg", "img_9.jpg", "IMG_10.jpg", "IMG_010b.jpg"]
        );
        assert_eq!(natural("a", "ab"), Ordering::Less);
        assert_eq!(natural("Ñu", "ñu"), Ordering::Equal);
    }

    #[test]
    fn the_image_on_screen_survives_a_new_order() {
        let items = vec![item("a", 3), item("b", 1), item("c", 2)];
        let mut gallery = Gallery::new(items, Sorting::default());
        gallery.show_index(1);
        gallery.set_sorting(Sorting {
            key: SortKey::Size,
            descending: true,
        });
        assert_eq!(names(&gallery), ["a", "c", "b"]);
        assert_eq!(shown(&gallery), "b");
    }

    #[test]
    fn the_ends_stop_or_wrap() {
        let mut gallery = gallery(&["a", "b", "c"]);
        assert_eq!(gallery.neighbor(-1, false), None);
        assert_eq!(gallery.neighbor(-1, true), Some(2));
        gallery.show_index(2);
        assert_eq!(gallery.neighbor(1, false), None);
        assert_eq!(gallery.neighbor(1, true), Some(0));
        assert_eq!(Gallery::default().neighbor(1, true), None);
    }

    #[test]
    fn the_next_image_takes_the_place_of_a_deleted_one() {
        let mut gallery = gallery(&["a", "b", "c"]);
        gallery.show_index(1);
        gallery.remove(&["/photos/b".into()]);
        assert_eq!(shown(&gallery), "c");
        gallery.remove(&["/photos/c".into()]);
        assert_eq!(
            shown(&gallery),
            "a",
            "the last one gives way to the one before"
        );
        gallery.insert(item("b", 1));
        assert_eq!((shown(&gallery), gallery.len()), ("a", 2));
    }

    #[test]
    fn a_selection_grows_from_where_it_started() {
        let mut gallery = gallery(&["a", "b", "c", "d"]);
        gallery.select_only(2);
        gallery.extend_to(0);
        assert_eq!(gallery.selected().len(), 3);
        gallery.extend_to(3);
        assert_eq!(gallery.selected().len(), 2, "c and d");
        gallery.toggle(3);
        assert!(!gallery.is_selected(Path::new("/photos/d")));
        gallery.remove(&["/photos/c".into()]);
        assert!(gallery.selected().is_empty());
    }
}
