//! What must hold of every display list, whatever page made it.

use crate::display_list::{DisplayList, Item};
use crate::geom::{Edges, Point, Rect, Size};

/// A vertical extent `[top, bottom]`.
type Span = (f32, f32);

/// Most bands of the page `check_list` replays through `visible`.
const MAX_BANDS: usize = 48;

/// Checks everything the contract says of a list laid out for a viewport of
/// `viewport` px (already clamped): sizes and rectangles finite, clips
/// balanced, indices and string ranges valid, and `visible` agreeing with a
/// brute-force filter on bands of the page.
pub fn check_list(list: &DisplayList, viewport: Size) -> Result<(), String> {
    let size = list.size();
    if !(size.width.is_finite() && size.height.is_finite()) {
        return Err(format!("page size {size:?} is not finite"));
    }
    if size.width < viewport.width || size.height < viewport.height {
        return Err(format!(
            "page size {size:?} is smaller than the viewport {viewport:?}"
        ));
    }
    check_items(list.items(), list.images().len())?;
    for (at, item) in list.items().iter().enumerate() {
        if let Item::Text { text, .. } = item {
            check_range(list, text, &format!("item {at}'s text"))?;
        }
    }
    for link in list.links() {
        check_rect(link.rect, "a link")?;
        check_range(list, &link.href, "a link's href")?;
    }
    for (at, run) in list.reading_order().iter().enumerate() {
        if !matches!(list.items().get(run.item as usize), Some(Item::Text { .. })) {
            return Err(format!(
                "reading-order run {at} names item {}, which is not text",
                run.item
            ));
        }
    }
    // The readers' side must survive the same list.
    let runs = u32::try_from(list.reading_order().len()).unwrap_or(u32::MAX);
    let from = crate::TextPosition { run: 0, offset: 0 };
    let to = crate::TextPosition {
        run: runs,
        offset: u32::MAX,
    };
    let _ = list.selected_text(from, to);
    for link in list.links().iter().take(64) {
        let centre = Point {
            x: link.rect.x + link.rect.width / 2.0,
            y: link.rect.y + link.rect.height / 2.0,
        };
        let _ = list.link_at(centre);
    }
    for (top, bottom) in bands(list, viewport) {
        check_visible(list, top, bottom)?;
    }
    Ok(())
}

/// The structural invariants of a raw item sequence: clips balanced (no pop
/// without a push, none left open), every number finite, gradient stops in
/// 0..=1, image indices below `images`.
pub fn check_items(items: &[Item], images: usize) -> Result<(), String> {
    let mut open = 0usize;
    for (at, item) in items.iter().enumerate() {
        match item {
            Item::PushClip { .. } => open += 1,
            Item::PopClip => {
                open = open
                    .checked_sub(1)
                    .ok_or(format!("item {at} pops a clip nothing pushed"))?;
            }
            _ => {}
        }
        check_item(item).map_err(|why| format!("item {at} ({}): {why}", kind(item)))?;
        if let Item::Image { image, .. } | Item::Tiles { image, .. } = item
            && *image as usize >= images
        {
            return Err(format!("item {at} shows image {image} of {images}"));
        }
    }
    if open != 0 {
        return Err(format!("{open} clip(s) are never popped"));
    }
    Ok(())
}

fn kind(item: &Item) -> &'static str {
    match item {
        Item::Rect { .. } => "Rect",
        Item::Border { .. } => "Border",
        Item::Text { .. } => "Text",
        Item::Image { .. } => "Image",
        Item::Tiles { .. } => "Tiles",
        Item::Gradient { .. } => "Gradient",
        Item::PushClip { .. } => "PushClip",
        Item::PopClip => "PopClip",
    }
}

fn name_at(items: &[Item], at: usize) -> &'static str {
    items.get(at).map_or("?", kind)
}

fn check_item(item: &Item) -> Result<(), String> {
    match item {
        Item::Rect { rect, radii, .. }
        | Item::PushClip { rect, radii }
        | Item::Image {
            dest: rect, radii, ..
        } => {
            check_rect(*rect, "rect")?;
            check_radii(radii)
        }
        Item::Border {
            rect,
            radii,
            widths,
            ..
        } => {
            check_rect(*rect, "rect")?;
            check_radii(radii)?;
            check_edges(widths)
        }
        Item::Text {
            rect,
            baseline,
            size,
            letter_spacing,
            word_spacing,
            ..
        } => {
            check_rect(*rect, "rect")?;
            finite(
                &[*baseline, *size, *letter_spacing, *word_spacing],
                "text metrics",
            )
        }
        Item::Tiles {
            area,
            radii,
            origin,
            tile,
            ..
        } => {
            check_rect(*area, "area")?;
            check_radii(radii)?;
            finite(
                &[origin.x, origin.y, tile.width, tile.height],
                "tile geometry",
            )
        }
        Item::Gradient {
            rect,
            radii,
            angle,
            stops,
        } => {
            check_rect(*rect, "rect")?;
            check_radii(radii)?;
            finite(&[*angle], "angle")?;
            match stops
                .iter()
                .find(|(offset, _)| !(0.0..=1.0).contains(offset))
            {
                Some((offset, _)) => Err(format!("a gradient stop is at {offset}, outside 0..=1")),
                None => Ok(()),
            }
        }
        Item::PopClip => Ok(()),
    }
}

fn finite(numbers: &[f32], what: &str) -> Result<(), String> {
    match numbers.iter().find(|n| !n.is_finite()) {
        Some(n) => Err(format!("{what} contain {n}")),
        None => Ok(()),
    }
}

fn check_rect(rect: Rect, what: &str) -> Result<(), String> {
    finite(&[rect.x, rect.y, rect.width, rect.height], what)
}

fn check_radii(radii: &[Size; 4]) -> Result<(), String> {
    let all: Vec<f32> = radii.iter().flat_map(|r| [r.width, r.height]).collect();
    finite(&all, "radii")
}

fn check_edges(edges: &Edges<f32>) -> Result<(), String> {
    finite(
        &[edges.top, edges.right, edges.bottom, edges.left],
        "border widths",
    )
}

fn check_range(list: &DisplayList, range: &std::ops::Range<u32>, what: &str) -> Result<(), String> {
    if range.start > range.end || list.text(range).len() != (range.end - range.start) as usize {
        return Err(format!(
            "{what} {range:?} is not a valid range of the list's text"
        ));
    }
    Ok(())
}

/// The bands `check_list` replays: the page, each viewport-high window down
/// it, and slivers at the edges of a spread of items, where culling goes
/// wrong first.
fn bands(list: &DisplayList, viewport: Size) -> Vec<(f32, f32)> {
    let height = list.size().height;
    let mut bands = vec![
        (0.0, height),
        (0.0, 0.0),
        (height, height + 100.0),
        (-50.0, 0.5),
    ];
    let window = viewport.height.max(1.0);
    let mut top = 0.0;
    while top < height && bands.len() < MAX_BANDS / 2 {
        bands.push((top, top + window));
        top += window / 2.0;
    }
    let step = (list.items().len() / (MAX_BANDS / 2)).max(1);
    for rect in list.items().iter().step_by(step).filter_map(Item::bounds) {
        bands.push((rect.y - 0.5, rect.y + 0.5));
        bands.push((rect.y + rect.height - 0.5, rect.y + rect.height + 0.5));
    }
    bands.truncate(MAX_BANDS * 2);
    bands
}

/// Per item, whether a viewport showing `top..bottom` must replay it, and
/// whether it may. Brute force, from the contract alone: an item's visible
/// extent is its vertical span cut by every clip around it; it must be
/// replayed if that overlaps the band by more than a point, and may be if
/// it touches it. A clip's pop has its push's extent. A rectangle with a
/// number that is not finite is hidden.
pub fn expected_visible(items: &[Item], top: f32, bottom: f32) -> Vec<(bool, bool)> {
    // The visible extent of each open clip. It is already cut by the clips
    // outside it, so the innermost one is every enclosing clip's cut.
    let mut open: Vec<Option<Span>> = Vec::new();
    let cut = |own: Option<Span>, open: &[Option<Span>]| match (own, open.last()) {
        (Some(own), Some(clip)) => {
            let clip = (*clip)?;
            let cut = (own.0.max(clip.0), own.1.min(clip.1));
            (cut.0 <= cut.1).then_some(cut)
        }
        (own, None) => own,
        (None, Some(_)) => None,
    };
    items
        .iter()
        .map(|item| {
            let shown = match item {
                Item::PopClip => open.pop().flatten(),
                Item::PushClip { rect, .. } => {
                    let shown = cut(span(*rect), &open);
                    open.push(shown);
                    shown
                }
                other => cut(other.bounds().and_then(span), &open),
            };
            match shown {
                Some((a, b)) => (a < bottom && b > top && a < b, a <= bottom && b >= top),
                None => (false, false),
            }
        })
        .collect()
}

fn span(rect: Rect) -> Option<Span> {
    let bottom = rect.y + rect.height;
    ([rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|n| n.is_finite())
        && bottom.is_finite())
    .then_some((rect.y, bottom))
}

fn check_visible(list: &DisplayList, top: f32, bottom: f32) -> Result<(), String> {
    let items = list.items();
    let band = format!("band {top}..{bottom}");
    let base = items.as_ptr() as usize;
    let mut shown = vec![false; items.len()];
    let mut previous = None;
    for item in list.visible(top, bottom) {
        let at = (std::ptr::from_ref(item) as usize)
            .checked_sub(base)
            .map(|bytes| bytes / std::mem::size_of::<Item>())
            .filter(|at| *at < items.len())
            .ok_or(format!(
                "{band}: visible() returned an item that is not in the list"
            ))?;
        if previous.is_some_and(|p| p >= at) {
            return Err(format!(
                "{band}: visible() is out of paint order at item {at}"
            ));
        }
        previous = Some(at);
        shown[at] = true;
    }
    for (at, ((must, may), &shown)) in expected_visible(items, top, bottom)
        .into_iter()
        .zip(&shown)
        .enumerate()
    {
        if must && !shown {
            return Err(format!(
                "{band}: visible() leaves out item {at} ({}), which lies in it",
                name_at(items, at)
            ));
        }
        if shown && !may {
            return Err(format!(
                "{band}: visible() returns item {at} ({}), which lies outside it",
                name_at(items, at)
            ));
        }
    }
    let mut depth = 0i64;
    for (item, _) in items.iter().zip(&shown).filter(|(_, s)| **s) {
        match item {
            Item::PushClip { .. } => depth += 1,
            Item::PopClip => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return Err(format!("{band}: visible() pops a clip it did not push"));
        }
    }
    if depth != 0 {
        return Err(format!("{band}: visible() leaves {depth} clip(s) open"));
    }
    Ok(())
}
