//! CSS `font-family` lists as Chrome resolves them on Windows.
//!
//! win32ui maps the generic names to different faces (Cambria, Segoe UI),
//! so the host resolves the list itself and never lets a generic name
//! through: `serif` is Times New Roman, `sans-serif` Arial, `monospace`
//! Consolas, the default Times New Roman, and `Helvetica` is Arial.

/// What the page asks for when nothing it names is installed.
const DEFAULT_FAMILY: &str = "Times New Roman";

/// One entry of a family list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Family {
    /// A generic keyword (unquoted).
    Generic(Generic),
    /// A family name, quotes removed.
    Named(String),
}

/// The CSS generic families Chrome on Windows has a face for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generic {
    Serif,
    SansSerif,
    Monospace,
    Cursive,
    Fantasy,
    SystemUi,
    Emoji,
    Math,
}

impl Generic {
    fn from_keyword(name: &str) -> Option<Generic> {
        Some(match name.to_ascii_lowercase().as_str() {
            "serif" | "ui-serif" | "fangsong" => Generic::Serif,
            "sans-serif" | "ui-sans-serif" | "ui-rounded" => Generic::SansSerif,
            "monospace" | "ui-monospace" => Generic::Monospace,
            "cursive" => Generic::Cursive,
            "fantasy" => Generic::Fantasy,
            "system-ui" => Generic::SystemUi,
            "emoji" => Generic::Emoji,
            "math" => Generic::Math,
            _ => return None,
        })
    }

    /// The installed face Chrome on Windows uses for it.
    pub fn face(self) -> &'static str {
        match self {
            Generic::Serif => "Times New Roman",
            Generic::SansSerif => "Arial",
            Generic::Monospace => "Consolas",
            Generic::Cursive => "Comic Sans MS",
            Generic::Fantasy => "Impact",
            Generic::SystemUi => "Segoe UI",
            Generic::Emoji => "Segoe UI Emoji",
            Generic::Math => "Cambria Math",
        }
    }
}

/// Splits a comma-separated list, honouring quotes (a quoted name may hold
/// a comma), and drops empty entries.
pub fn parse(list: &str) -> Vec<Family> {
    let mut families = Vec::new();
    let mut name = String::new();
    let mut quote: Option<char> = None;
    let mut quoted = false;
    for c in list.chars().chain(std::iter::once(',')) {
        match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                quoted = true;
            }
            (Some(open), c) if c == open => quote = None,
            (None, ',') => {
                push(&mut families, &name, quoted);
                name.clear();
                quoted = false;
            }
            (_, c) => name.push(c),
        }
    }
    families
}

fn push(families: &mut Vec<Family>, raw: &str, quoted: bool) {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return;
    }
    // A quoted "serif" names a family called serif; only the keyword is
    // generic.
    families.push(match Generic::from_keyword(&name).filter(|_| !quoted) {
        Some(generic) => Family::Generic(generic),
        None => Family::Named(name),
    });
}

/// The installed-face name Chrome on Windows substitutes for a name that
/// is not a Windows font.
fn substitute(name: &str) -> &str {
    match name.to_ascii_lowercase().as_str() {
        "helvetica" => "Arial",
        "times" => "Times New Roman",
        "courier" => "Courier New",
        _ => name,
    }
}

/// The face names to try, most wanted first, ending with the default face.
/// The first one that is installed supplies the metrics; the rest only
/// supply glyphs the first lacks.
pub fn candidates(list: &str) -> Vec<String> {
    let mut faces: Vec<String> = parse(list)
        .into_iter()
        .map(|family| match family {
            Family::Generic(generic) => generic.face().to_owned(),
            Family::Named(name) => substitute(&name).to_owned(),
        })
        // win32ui splits on commas without regard to quotes.
        .filter(|face| !face.contains(','))
        .collect();
    faces.push(DEFAULT_FAMILY.to_owned());
    faces
}

/// [`candidates`] as the single list string win32ui's `FontSpec` takes.
pub fn font_list(list: &str) -> String {
    candidates(list).join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_trims_and_unquotes() {
        assert_eq!(
            parse(" Arial ,'Segoe UI', \"Arial  Black\" ,, "),
            [
                Family::Named("Arial".into()),
                Family::Named("Segoe UI".into()),
                Family::Named("Arial Black".into()),
            ]
        );
    }

    #[test]
    fn a_quoted_name_may_contain_a_comma() {
        assert_eq!(parse("\"A, B\", serif")[0], Family::Named("A, B".into()));
        assert!(!font_list("\"A, B\"").contains("A, B"));
    }

    #[test]
    fn generic_keywords_are_case_insensitive_and_unquoted_only() {
        assert_eq!(parse("SERIF")[0], Family::Generic(Generic::Serif));
        assert_eq!(parse("'serif'")[0], Family::Named("serif".into()));
    }

    #[test]
    fn maps_generics_like_chrome_on_windows() {
        assert_eq!(candidates("serif")[0], "Times New Roman");
        assert_eq!(candidates("sans-serif")[0], "Arial");
        assert_eq!(candidates("Monospace")[0], "Consolas");
        assert_eq!(candidates("cursive")[0], "Comic Sans MS");
        assert_eq!(candidates("fantasy")[0], "Impact");
    }

    #[test]
    fn helvetica_is_arial_and_the_default_comes_last() {
        assert_eq!(
            candidates("Helvetica, Verdana"),
            ["Arial", "Verdana", "Times New Roman"]
        );
    }

    #[test]
    fn an_empty_list_is_the_default_face() {
        assert_eq!(candidates(" , "), ["Times New Roman"]);
        assert_eq!(font_list(""), "Times New Roman");
    }

    #[test]
    fn order_is_kept() {
        assert_eq!(
            font_list("Segoe UI, 'Helvetica Neue', sans-serif"),
            "Segoe UI, Helvetica Neue, Arial, Times New Roman"
        );
    }
}
