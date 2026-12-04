//! Parsing selector lists (Selectors 4, the subset PLAN.md scopes in).
//!
//! As in a browser, one invalid selector invalidates its whole list, and
//! so the rule; an unknown pseudo-class is invalid, while a known one that
//! can never match statically (`:hover`) is [`Simple::Never`], and a
//! pseudo-element or a pseudo-class the engine cannot evaluate (`:has()`)
//! is [`Simple::Unsupported`]. `:is()` and `:where()` forgive invalid
//! arguments.
//!
//! Hostile input is bounded twice: `cssparser`'s nesting limit stops
//! recursion through `:not(:not(…))`, and every component, nested ones
//! included, counts against [`MAX_SELECTOR_COMPONENTS`]. A selector nested
//! in another may not itself nest a complex selector, which keeps matching
//! polynomial (Chrome allows it; no mail does it).

use cssparser::{Parser, Token};

use super::selector::{
    AttributeCase, AttributeMatch, AttributeSelector, Combinator, Component, Nth, Selector, Simple,
    Specificity,
};
use super::tokens::{PResult, invalid, lower};
use crate::limits::MAX_SELECTOR_COMPONENTS;

/// Where a selector is being parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// A rule's selector list.
    Top,
    /// The argument of a functional pseudo-class in a top-level selector:
    /// complex selectors allowed.
    Argument,
    /// Deeper: compound selectors only.
    Nested,
}

/// Parses a comma-separated selector list: the prelude of a style rule.
pub fn parse_selector_list(input: &mut Parser<'_>) -> PResult<Vec<Selector>> {
    input.parse_comma_separated(|input| {
        let mut budget = MAX_SELECTOR_COMPONENTS;
        complex(input, Level::Top, &mut budget)
    })
}

fn spend(budget: &mut usize) -> PResult<()> {
    *budget = match budget.checked_sub(1) {
        Some(left) => left,
        None => return invalid(),
    };
    Ok(())
}

/// One complex selector, up to the next comma or the end.
fn complex(input: &mut Parser<'_>, level: Level, budget: &mut usize) -> PResult<Selector> {
    input.skip_whitespace();
    let mut components = Vec::new();
    let mut specificity = Specificity::default();
    loop {
        let (compound, compound_specificity, pseudo_element) = compound(input, level, budget)?;
        specificity = specificity.plus(compound_specificity);
        components.push(compound);
        let Some(combinator) = combinator(input)? else {
            break;
        };
        if pseudo_element || level == Level::Nested {
            return invalid();
        }
        spend(budget)?;
        components.push(vec![Component::Combinator(combinator)]);
    }
    // Rightmost first, a compound's simple selectors kept in source order.
    let components = components.into_iter().rev().flatten().collect();
    Ok(Selector {
        components,
        specificity,
    })
}

/// The combinator after a compound, or `None` at the end of the selector.
fn combinator(input: &mut Parser<'_>) -> PResult<Option<Combinator>> {
    let mut space = false;
    loop {
        let state = input.state();
        let combinator = match input.next_including_whitespace() {
            Err(_) => return Ok(None),
            Ok(Token::WhiteSpace(_)) => {
                space = true;
                continue;
            }
            Ok(Token::Delim('>')) => Combinator::Child,
            Ok(Token::Delim('+')) => Combinator::NextSibling,
            Ok(Token::Delim('~')) => Combinator::SubsequentSibling,
            Ok(_) if space => {
                input.reset(&state);
                Combinator::Descendant
            }
            Ok(_) => return invalid(),
        };
        input.skip_whitespace();
        return Ok(Some(combinator));
    }
}

/// A compound selector as components, its specificity, and whether it
/// ends in a pseudo-element.
fn compound(
    input: &mut Parser<'_>,
    level: Level,
    budget: &mut usize,
) -> PResult<(Vec<Component>, Specificity, bool)> {
    let mut simples = Vec::new();
    let mut specificity = Specificity::default();
    let mut any = false;
    let mut pseudo_element = false;
    let state = input.state();
    match input.next_including_whitespace() {
        Ok(Token::Ident(name)) => {
            let name = name.to_ascii_lowercase();
            simples.push(Simple::Type(name.into()));
            specificity = Specificity::new(0, 0, 1);
            any = true;
        }
        Ok(Token::Delim('*')) => any = true,
        _ => input.reset(&state),
    }
    if any && input.try_parse(|i| i.expect_delim('|')).is_ok() {
        // Namespaces are not supported: `ns|E` is never valid here.
        return invalid();
    }
    loop {
        let state = input.state();
        let token = match input.next_including_whitespace() {
            Ok(token) => token.clone(),
            Err(_) => break,
        };
        let simple = match token {
            Token::IDHash(_) | Token::Delim('.') | Token::SquareBracketBlock if pseudo_element => {
                return invalid();
            }
            Token::IDHash(id) => Some((Simple::Id(id.as_ref().into()), Specificity::new(1, 0, 0))),
            Token::Delim('.') => match input.next_including_whitespace() {
                Ok(Token::Ident(class)) => Some((
                    Simple::Class(class.as_ref().into()),
                    Specificity::new(0, 1, 0),
                )),
                _ => return invalid(),
            },
            Token::SquareBracketBlock => {
                let attribute = input.parse_nested_block(attribute)?;
                Some((
                    Simple::Attribute(Box::new(attribute)),
                    Specificity::new(0, 1, 0),
                ))
            }
            Token::Colon => {
                let (simple, weight, element) = pseudo(input, level, budget, pseudo_element)?;
                pseudo_element |= element;
                simple.map(|s| (s, weight))
            }
            _ => {
                input.reset(&state);
                break;
            }
        };
        any = true;
        if let Some((simple, weight)) = simple {
            spend(budget)?;
            simples.push(simple);
            specificity = specificity.plus(weight);
        }
    }
    if !any {
        return invalid();
    }
    let components = simples.into_iter().map(Component::Simple).collect();
    Ok((components, specificity, pseudo_element))
}

/// After a `:`: a pseudo-class or (after `::`, or a legacy single-colon
/// one) a pseudo-element. Returns the simple selector (none for one that
/// matches everything), its specificity, and whether it was an element.
fn pseudo(
    input: &mut Parser<'_>,
    level: Level,
    budget: &mut usize,
    after_element: bool,
) -> PResult<(Option<Simple>, Specificity, bool)> {
    let class = Specificity::new(0, 1, 0);
    let element = Specificity::new(0, 0, 1);
    match input.next_including_whitespace()?.clone() {
        Token::Colon => {
            match input.next_including_whitespace()?.clone() {
                Token::Ident(name) if is_pseudo_element(&name) => {}
                Token::Function(name) if is_functional_pseudo_element(&name) => {
                    input.parse_nested_block(|i| {
                        while i.next().is_ok() {}
                        Ok(())
                    })?;
                }
                _ => return invalid(),
            }
            if after_element {
                return invalid();
            }
            Ok((Some(Simple::Unsupported), element, true))
        }
        Token::Ident(name) => {
            let mut buffer = [0; 40];
            let name = lower(&name, &mut buffer).unwrap_or("");
            if matches!(name, "before" | "after" | "first-line" | "first-letter") {
                if after_element {
                    return invalid();
                }
                return Ok((Some(Simple::Unsupported), element, true));
            }
            let simple = pseudo_class(name).map_or_else(invalid, Ok)?;
            Ok((simple, class, false))
        }
        Token::Function(name) => {
            let mut buffer = [0; 40];
            let name = lower(&name, &mut buffer).unwrap_or("").to_owned();
            let (simple, weight) =
                input.parse_nested_block(|i| functional(&name, i, level, budget))?;
            Ok((Some(simple), weight, false))
        }
        _ => invalid(),
    }
}

/// A non-functional pseudo-class: `Some(None)` matches everything.
fn pseudo_class(name: &str) -> Option<Option<Simple>> {
    let nth = |from_end, of_type| {
        Simple::Nth(Nth {
            a: 0,
            b: 1,
            from_end,
            of_type,
        })
    };
    Some(Some(match name {
        "first-child" => nth(false, false),
        "last-child" => nth(true, false),
        "first-of-type" => nth(false, true),
        "last-of-type" => nth(true, true),
        "only-child" => Simple::OnlyChild { of_type: false },
        "only-of-type" => Simple::OnlyChild { of_type: true },
        "root" | "scope" => Simple::Root,
        "empty" => Simple::Empty,
        "link" | "any-link" | "-webkit-any-link" => Simple::Link,
        "defined" => return Some(None),
        "hover"
        | "active"
        | "focus"
        | "focus-visible"
        | "focus-within"
        | "visited"
        | "target"
        | "target-within"
        | "checked"
        | "disabled"
        | "enabled"
        | "indeterminate"
        | "default"
        | "required"
        | "optional"
        | "valid"
        | "invalid"
        | "in-range"
        | "out-of-range"
        | "read-only"
        | "read-write"
        | "placeholder-shown"
        | "autofill"
        | "-webkit-autofill"
        | "fullscreen"
        | "-webkit-full-screen"
        | "modal"
        | "popover-open"
        | "open"
        | "closed"
        | "playing"
        | "paused"
        | "user-invalid"
        | "user-valid"
        | "blank"
        | "-webkit-drag"
        | "host"
        | "past"
        | "current"
        | "future" => Simple::Never,
        _ => return None,
    }))
}

fn is_pseudo_element(name: &str) -> bool {
    let mut buffer = [0; 40];
    let Some(name) = lower(name, &mut buffer) else {
        return false;
    };
    name.starts_with("-webkit-")
        || matches!(
            name,
            "before"
                | "after"
                | "first-line"
                | "first-letter"
                | "selection"
                | "placeholder"
                | "marker"
                | "backdrop"
                | "file-selector-button"
                | "cue"
                | "grammar-error"
                | "spelling-error"
                | "target-text"
                | "search-text"
        )
}

fn is_functional_pseudo_element(name: &str) -> bool {
    ["part", "slotted", "highlight", "cue"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

/// The argument of a functional pseudo-class.
fn functional(
    name: &str,
    input: &mut Parser<'_>,
    level: Level,
    budget: &mut usize,
) -> PResult<(Simple, Specificity)> {
    let inner = match level {
        Level::Top => Level::Argument,
        Level::Argument | Level::Nested => Level::Nested,
    };
    let nth = |from_end, of_type, input: &mut Parser<'_>| -> PResult<(Simple, Specificity)> {
        let (a, b) = cssparser::parse_nth(input)?;
        let simple = if input.is_exhausted() {
            Simple::Nth(Nth {
                a,
                b,
                from_end,
                of_type,
            })
        } else {
            // `:nth-child(an+b of S)`: valid, not supported.
            input.expect_ident_matching("of")?;
            while input.next().is_ok() {}
            Simple::Unsupported
        };
        Ok((simple, Specificity::new(0, 1, 0)))
    };
    match name {
        "not" => {
            let list = input.parse_comma_separated(|i| complex(i, inner, budget))?;
            let weight = max_specificity(&list);
            if list.iter().any(Selector::is_unsupported) {
                return Ok((Simple::Unsupported, weight));
            }
            Ok((Simple::Not(list.into()), weight))
        }
        "is" | "matches" | "-webkit-any" | "where" => {
            let list = input.parse_comma_separated_ignoring_errors(|i| complex(i, inner, budget));
            let weight = if name == "where" {
                Specificity::default()
            } else {
                max_specificity(&list)
            };
            Ok((Simple::Is(list.into()), weight))
        }
        "nth-child" => nth(false, false, input),
        "nth-last-child" => nth(true, false, input),
        "nth-of-type" => nth(false, true, input),
        "nth-last-of-type" => nth(true, true, input),
        "has" | "lang" | "dir" | "host" | "host-context" | "state" => {
            while input.next().is_ok() {}
            Ok((Simple::Unsupported, Specificity::new(0, 1, 0)))
        }
        _ => invalid(),
    }
}

fn max_specificity(list: &[Selector]) -> Specificity {
    list.iter()
        .map(|selector| selector.specificity)
        .max()
        .unwrap_or_default()
}

/// The inside of `[…]`.
fn attribute(input: &mut Parser<'_>) -> PResult<AttributeSelector> {
    let name = input.expect_ident()?.to_ascii_lowercase();
    let operator = match input.next() {
        Err(_) => {
            return Ok(AttributeSelector {
                name: name.into(),
                operator: AttributeMatch::Exists,
                value: "".into(),
                case: AttributeCase::Sensitive,
            });
        }
        Ok(Token::Delim('=')) => AttributeMatch::Equals,
        Ok(Token::IncludeMatch) => AttributeMatch::Word,
        Ok(Token::DashMatch) => AttributeMatch::DashPrefix,
        Ok(Token::PrefixMatch) => AttributeMatch::Prefix,
        Ok(Token::SuffixMatch) => AttributeMatch::Suffix,
        Ok(Token::SubstringMatch) => AttributeMatch::Substring,
        Ok(_) => return invalid(),
    };
    let value: Box<str> = input.expect_ident_or_string()?.as_ref().into();
    let case = match input.try_parse(|i| i.expect_ident_cloned()) {
        Ok(flag) if flag.eq_ignore_ascii_case("i") => AttributeCase::Insensitive,
        Ok(flag) if flag.eq_ignore_ascii_case("s") => AttributeCase::Sensitive,
        Ok(_) => return invalid(),
        Err(_) if html_case_insensitive(&name) => AttributeCase::Html,
        Err(_) => AttributeCase::Sensitive,
    };
    input.expect_exhausted()?;
    Ok(AttributeSelector {
        name: name.into(),
        operator,
        value,
        case,
    })
}

/// HTML §4.16.2: attributes whose values selectors compare ASCII
/// case-insensitively on HTML elements.
fn html_case_insensitive(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "accept",
        "accept-charset",
        "align",
        "alink",
        "axis",
        "bgcolor",
        "charset",
        "checked",
        "clear",
        "codetype",
        "color",
        "compact",
        "declare",
        "defer",
        "dir",
        "direction",
        "disabled",
        "enctype",
        "face",
        "frame",
        "hreflang",
        "http-equiv",
        "lang",
        "language",
        "link",
        "media",
        "method",
        "multiple",
        "nohref",
        "noresize",
        "noshade",
        "nowrap",
        "readonly",
        "rel",
        "rev",
        "rules",
        "scope",
        "scrolling",
        "selected",
        "shape",
        "target",
        "text",
        "type",
        "valign",
        "valuetype",
        "vlink",
    ];
    NAMES.contains(&name)
}
