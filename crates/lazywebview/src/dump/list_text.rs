//! The display list as stable text, one item per line: what a paint test
//! snapshots, and what a person reads when a backend draws the wrong thing.

use std::fmt::Write;

use super::num;
use crate::display_list::{DisplayList, Item};

pub fn display_list_text(list: &DisplayList) -> String {
    let mut out = String::new();
    let size = list.size();
    let _ = writeln!(out, "size {} {}", num(size.width), num(size.height));
    let mut depth = 0usize;
    for item in list.items() {
        if matches!(item, Item::PopClip) {
            depth = depth.saturating_sub(1);
        }
        let _ = write!(out, "{:width$}", "", width = depth * 2);
        match item {
            Item::Text {
                rect,
                baseline,
                font,
                size,
                color,
                letter_spacing,
                word_spacing,
                text,
            } => {
                let _ = writeln!(
                    out,
                    "text {} {} w={} base={} font={} size={} ls={} ws={} #{:02x}{:02x}{:02x}{:02x} {:?}",
                    num(rect.x),
                    num(rect.y),
                    num(rect.width),
                    num(*baseline),
                    font.0,
                    num(*size),
                    num(*letter_spacing),
                    num(*word_spacing),
                    color.r,
                    color.g,
                    color.b,
                    color.a,
                    list.text(text)
                );
            }
            other => {
                let _ = writeln!(out, "{other:?}");
            }
        }
        if matches!(item, Item::PushClip { .. }) {
            depth += 1;
        }
    }
    for link in list.links() {
        let r = link.rect;
        let _ = writeln!(
            out,
            "link {} {} {} {} {}",
            num(r.x),
            num(r.y),
            num(r.width),
            num(r.height),
            list.text(&link.href)
        );
    }
    for image in list.images() {
        let relayout = if image.affects_layout {
            " relayout"
        } else {
            ""
        };
        let _ = writeln!(out, "image {}{relayout}", image.url);
    }
    out
}
