//! Making a [`DisplayList`].

use std::collections::HashMap;
use std::ops::Range;

use super::{CullIndex, DisplayList, ImageRef, Item, Link, Separator, TextRun};
use crate::geom::{Rect, Size};

/// Collects items, strings, images, links and the reading order, then
/// [`build`](Self::build)s a consistent list.
#[derive(Debug, Default)]
pub struct DisplayListBuilder {
    list: DisplayList,
    image_index: HashMap<String, u32>,
    /// Where each href is stored, so a link split over many lines (or
    /// repeated down a mail) stores its text once.
    href_index: HashMap<String, Range<u32>>,
    /// Clips pushed and not yet popped.
    open_clips: usize,
}

impl DisplayListBuilder {
    /// An empty list for a page of `size`.
    pub fn new(size: Size) -> Self {
        DisplayListBuilder {
            list: DisplayList {
                size,
                ..DisplayList::default()
            },
            image_index: HashMap::new(),
            href_index: HashMap::new(),
            open_clips: 0,
        }
    }

    /// Appends an item and returns its index. A pop with no open push is
    /// dropped, so a replaying backend can trust the list's clips.
    pub fn push(&mut self, item: Item) -> u32 {
        let index = u32::try_from(self.list.items.len()).unwrap_or(u32::MAX);
        match item {
            Item::PushClip { .. } => self.open_clips += 1,
            Item::PopClip if self.open_clips == 0 => return index,
            Item::PopClip => self.open_clips -= 1,
            _ => {}
        }
        self.list.items.push(item);
        index
    }

    /// Stores a string for an item to refer to.
    pub fn push_str(&mut self, text: &str) -> Range<u32> {
        let start = u32::try_from(self.list.text.len()).unwrap_or(u32::MAX);
        self.list.text.push_str(text);
        start..u32::try_from(self.list.text.len()).unwrap_or(u32::MAX)
    }

    /// The index of the image at `url`, added on first use. An image is
    /// marked as affecting layout if any use of it does.
    pub fn image(&mut self, url: &str, affects_layout: bool) -> u32 {
        if let Some(&index) = self.image_index.get(url) {
            if let Some(image) = self.list.images.get_mut(index as usize) {
                image.affects_layout |= affects_layout;
            }
            return index;
        }
        let index = u32::try_from(self.list.images.len()).unwrap_or(u32::MAX);
        self.list.images.push(ImageRef {
            url: url.to_owned(),
            affects_layout,
        });
        self.image_index.insert(url.to_owned(), index);
        index
    }

    /// Adds a link rectangle.
    pub fn link(&mut self, rect: Rect, href: &str) {
        let href = match self.href_index.get(href) {
            Some(range) => range.clone(),
            None => {
                let range = self.push_str(href);
                self.href_index.insert(href.to_owned(), range.clone());
                range
            }
        };
        self.list.links.push(Link { rect, href });
    }

    /// Appends the [`Item::Text`] at `item` to the reading order.
    pub fn text_run(&mut self, item: u32, before: Separator) {
        self.list.reading_order.push(TextRun { item, before });
    }

    /// The finished list: clips left open are closed at the end, and
    /// reading-order entries that are not text are dropped.
    pub fn build(self) -> DisplayList {
        let mut list = self.list;
        list.items
            .extend(std::iter::repeat_n(Item::PopClip, self.open_clips));
        let items = &list.items;
        list.reading_order
            .retain(|run| matches!(items.get(run.item as usize), Some(Item::Text { .. })));
        list.index = CullIndex::new(&list.items);
        list
    }
}
