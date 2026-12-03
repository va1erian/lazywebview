//! Mouse and keyboard: scrolling, selection, links and the clipboard.

use lazywebview::Point;
use win32ui::{CursorShape, Input, Key, Modifiers, MouseButton, WidgetCx};

use super::{Drag, State, WebViewEvent, WebWidget, content_px, scroll, viewport_px};
use crate::selection::{self, Selection};
use crate::url;

/// How far the pointer may move between press and release and still be a
/// click, in device pixels.
const CLICK_SLOP: i32 = 4;

pub(super) fn handle(widget: &WebWidget, input: Input, cx: &mut WidgetCx<WebViewEvent>) {
    match input {
        Input::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => press(widget, x, y, cx),
        Input::MouseMove { x, y, .. } => hover(widget, x, y, cx),
        Input::MouseUp {
            button: MouseButton::Left,
            x,
            y,
            ..
        } => release(widget, x, y, cx),
        Input::MouseWheel {
            delta,
            horizontal: false,
            ..
        } => {
            let mut state = widget.state.borrow_mut();
            let scale = state.scale;
            let mut rest = state.wheel_rest;
            let by = scroll::wheel_pixels(delta, scale, &mut rest);
            state.wheel_rest = rest;
            scroll_by(&mut state, by);
            cx.invalidate();
        }
        Input::KeyDown { key, modifiers, .. } => key_down(widget, key, modifiers, cx),
        Input::CaptureChanged | Input::KillFocus => widget.state.borrow_mut().drag = None,
        Input::Frame => {
            let mut state = widget.state.borrow_mut();
            if let Some(started) = state.frame_started.take() {
                let took = started.elapsed();
                state.stats.frames += 1;
                state.stats.last = took;
                state.stats.worst = state.stats.worst.max(took);
            }
            if std::mem::take(&mut state.repaint) {
                cx.invalidate();
            }
        }
        _ => {}
    }
}

fn scroll_by(state: &mut State, pixels: i32) {
    state.scroll = scroll::clamp(state.scroll + pixels, content_px(state), viewport_px(state));
}

fn page_point(state: &State, x: i32, y: i32) -> Point {
    Point {
        x: x as f32 / state.scale,
        y: (y + state.scroll) as f32 / state.scale,
    }
}

/// Whether `x` is in the strip the scrollbar occupies.
fn on_bar(state: &State, x: i32, width: i32) -> bool {
    let strip = ((scroll::BAR_WIDTH + 2.0 * scroll::BAR_MARGIN) * state.scale) as i32;
    x >= width - strip
        && scroll::thumb(
            content_px(state),
            viewport_px(state),
            state.scroll,
            state.scale,
        )
        .is_some()
}

fn press(widget: &WebWidget, x: i32, y: i32, cx: &mut WidgetCx<WebViewEvent>) {
    cx.focus();
    let mut state = widget.state.borrow_mut();
    if on_bar(&state, x, cx.bounds().width()) {
        press_bar(&mut state, y);
        cx.capture();
        cx.invalidate();
        return;
    }
    let anchor = state
        .page
        .as_ref()
        .and_then(|page| selection::position_at(&page.list, &page.fonts, page_point(&state, x, y)));
    state.selection = None;
    state.drag = Some(Drag::Text {
        anchor,
        press: (x, y),
        moved: false,
    });
    cx.capture();
    cx.invalidate();
}

/// A press on the scrollbar: grab the thumb, or page toward the pointer.
fn press_bar(state: &mut State, y: i32) {
    let (content, viewport) = (content_px(state), viewport_px(state));
    let Some(thumb) = scroll::thumb(content, viewport, state.scroll, state.scale) else {
        return;
    };
    let y = y as f32;
    if y >= thumb.top && y < thumb.top + thumb.height {
        state.drag = Some(Drag::Thumb {
            grab: y - thumb.top,
        });
    } else {
        let page = scroll::page(viewport, state.scale);
        scroll_by(state, if y < thumb.top { -page } else { page });
    }
}

fn hover(widget: &WebWidget, x: i32, y: i32, cx: &mut WidgetCx<WebViewEvent>) {
    let mut state = widget.state.borrow_mut();
    match state.drag {
        Some(Drag::Thumb { grab }) => {
            let (content, viewport) = (content_px(&state), viewport_px(&state));
            state.scroll =
                scroll::offset_for_thumb(content, viewport, state.scale, y as f32 - grab);
            cx.invalidate();
        }
        Some(Drag::Text {
            anchor,
            press,
            moved,
        }) => {
            let moved =
                moved || (x - press.0).abs() > CLICK_SLOP || (y - press.1).abs() > CLICK_SLOP;
            state.drag = Some(Drag::Text {
                anchor,
                press,
                moved,
            });
            if moved {
                extend_selection(&mut state, anchor, x, y);
                cx.cursor(CursorShape::IBeam);
                cx.invalidate();
            }
        }
        None => {
            let shape = cursor_at(&state, x, y, cx.bounds().width());
            cx.cursor(shape);
        }
    }
}

/// Moves the selection's far end to the pointer, scrolling when the
/// pointer is dragged past the top or bottom edge.
fn extend_selection(state: &mut State, anchor: Option<lazywebview::TextPosition>, x: i32, y: i32) {
    let viewport = viewport_px(state);
    let overshoot = if y < 0 { y } else { (y - viewport).max(0) };
    scroll_by(state, (overshoot / 4).clamp(-40, 40));
    let focus = state
        .page
        .as_ref()
        .and_then(|page| selection::position_at(&page.list, &page.fonts, page_point(state, x, y)));
    state.selection = anchor
        .zip(focus)
        .map(|(anchor, focus)| Selection { anchor, focus });
}

fn cursor_at(state: &State, x: i32, y: i32, width: i32) -> CursorShape {
    let Some(page) = &state.page else {
        return CursorShape::Arrow;
    };
    if on_bar(state, x, width) {
        return CursorShape::Arrow;
    }
    let point = page_point(state, x, y);
    if page
        .list
        .link_at(point)
        .is_some_and(|href| url::link_target(href).is_some())
    {
        CursorShape::Hand
    } else if selection::text_at(&page.list, point) {
        CursorShape::IBeam
    } else {
        CursorShape::Arrow
    }
}

fn release(widget: &WebWidget, x: i32, y: i32, cx: &mut WidgetCx<WebViewEvent>) {
    // Taken before releasing capture: Windows answers that with
    // `CaptureChanged`, which clears the drag.
    let drag = widget.state.borrow_mut().drag.take();
    cx.release_capture();
    let state = widget.state.borrow();
    cx.invalidate();
    let Some(Drag::Text {
        press,
        moved: false,
        ..
    }) = drag
    else {
        return;
    };
    let Some(page) = &state.page else { return };
    let down = page.list.link_at(page_point(&state, press.0, press.1));
    let up = page.list.link_at(page_point(&state, x, y));
    if let (Some(down), Some(up)) = (down, up)
        && down == up
        && let Some(target) = url::link_target(down)
    {
        cx.emit(WebViewEvent::LinkClicked(target.to_owned()));
    }
}

fn key_down(widget: &WebWidget, key: Key, modifiers: Modifiers, cx: &mut WidgetCx<WebViewEvent>) {
    if modifiers.ctrl {
        match key {
            Key::A => {
                widget.select_all();
                cx.invalidate();
            }
            Key::C => {
                if let Some(text) = widget.selected_text() {
                    let _ = win32ui::clipboard::set_text(widget.clipboard_owner, &text);
                }
            }
            _ => {}
        }
        return;
    }
    let mut state = widget.state.borrow_mut();
    let (content, viewport) = (content_px(&state), viewport_px(&state));
    let line = (scroll::LINE * state.scale) as i32;
    let page = scroll::page(viewport, state.scale);
    let target = match key {
        Key::UP => state.scroll - line,
        Key::DOWN => state.scroll + line,
        Key::PAGE_UP => state.scroll - page,
        Key::PAGE_DOWN => state.scroll + page,
        Key::SPACE if modifiers.shift => state.scroll - page,
        Key::SPACE => state.scroll + page,
        Key::HOME => 0,
        Key::END => scroll::max_offset(content, viewport),
        _ => return,
    };
    state.scroll = scroll::clamp(target, content, viewport);
    cx.invalidate();
}
