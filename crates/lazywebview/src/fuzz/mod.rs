//! What the seeded fuzz tests (`tests/fuzz/`) and the `cargo fuzz` targets
//! (`fuzz/`) share, compiled only with the `fuzz` feature so a shipping build
//! carries none of it: the engine's parser entry points (crate-private
//! otherwise), its limits, a trivial [`Host`](crate::Host), and the
//! invariants every display list must satisfy.

mod host;
mod invariants;
#[cfg(test)]
mod tests;

pub use host::TrivialHost;
pub use invariants::{check_items, check_list, expected_visible};

pub use crate::limits::{MAX_BOX_DEPTH, MAX_COORDINATE, MAX_DOM_DEPTH, MAX_NODES, clamp_px};

/// What the HTML parser built from one input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseStats {
    /// Nodes in the arena, detached ones included.
    pub nodes: usize,
    /// The deepest node reachable from the root, the root being at 0.
    pub depth: usize,
}

/// Runs the HTML parser alone and measures its tree.
pub fn parse_html(html: &str) -> ParseStats {
    let document = crate::html::parse(html);
    let mut depth = 0;
    let mut deepest = 0;
    let mut at = document.root();
    // Iterative: the tree may be as deep as the parser allows, and this
    // must not be what overflows the stack.
    loop {
        deepest = deepest.max(depth);
        if let Some(child) = document.first_child(at) {
            at = child;
            depth += 1;
            continue;
        }
        loop {
            if let Some(next) = document.next_sibling(at) {
                at = next;
                break;
            }
            match document.parent(at) {
                Some(parent) => {
                    at = parent;
                    depth -= 1;
                }
                None => {
                    return ParseStats {
                        nodes: document.len(),
                        depth: deepest,
                    };
                }
            }
        }
    }
}

/// Runs the style sheet parser alone; the number of rules it kept.
pub fn parse_stylesheet(css: &str) -> usize {
    crate::css::parse_stylesheet(css).rules.len()
}

/// Runs the `style=` attribute parser alone; the number of declarations.
pub fn parse_style_attribute(css: &str) -> usize {
    let mut declarations = Vec::new();
    crate::css::parse_declarations(css, &mut declarations);
    declarations.len()
}
