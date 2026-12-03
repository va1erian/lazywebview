//! Pages built to hit the engine's limits, where mutating a fixture rarely
//! gets: depth, width, size, and numbers at the edge of what a float holds.

use super::dict::{CSS, ENTITIES, TAGS};
use super::rng::Rng;

const PLACEHOLDER: &str = "data:image/gif;base64,R0lGODlhAQABAIAAAMzMzAAAACwAAAAAAQABAAACAkQBADs=";

/// Depths around every limit (`MAX_BOX_DEPTH` 256, `MAX_DOM_DEPTH` 512) and
/// far beyond.
const DEPTHS: &[usize] = &[
    1, 2, 7, 31, 63, 100, 255, 256, 257, 300, 511, 512, 513, 1000, 4096, 20_000,
];

/// Opening tags, each with the tag that closes it.
const UNITS: &[(&str, &str)] = &[
    ("<table><tr><td>", "</td></tr></table>"),
    ("<table width=100%><tr><td width=50%>", "</td></tr></table>"),
    ("<div>", "</div>"),
    ("<div style=\"float:left\">", "</div>"),
    ("<div style=\"display:inline-block;width:50%\">", "</div>"),
    ("<b>", "</b>"),
    ("<i><u>", "</u></i>"),
    ("<span style=\"padding:3px\">", "</span>"),
    ("<a href=x>", "</a>"),
    ("<font size=7>", "</font>"),
    ("<center>", "</center>"),
    ("<ul><li>", "</li></ul>"),
    ("<blockquote>", "</blockquote>"),
    ("<p>", "</p>"),
    ("<table><tbody><tr><th>", "</th></tr></tbody></table>"),
    (
        "<div style=\"overflow:hidden;border-radius:9px\">",
        "</div>",
    ),
];

/// Values for `colspan`, `rowspan` and kin.
const SPANS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "7",
    "1000",
    "1001",
    "65534",
    "65535",
    "65536",
    "2147483648",
    "4294967295",
    "4294967296",
    "-1",
    "abc",
    "99999999999999999999",
    "1e3",
    "+5",
    " 4 ",
    "",
];

/// Lengths a page can write that a float cannot hold, or holds badly.
const EXTREMES: &[&str] = &[
    "1e38px",
    "-1e38px",
    "3.4e38px",
    "99999999999px",
    "-99999999999px",
    "1e-45px",
    "0.0000001px",
    "16777217px",
    "100000000%",
    "-100000000%",
    "calc(1/0)",
    "calc(100% - 1e38px)",
    "9999999em",
    "9999999999vw",
    "1e999px",
    "0",
    "-0",
    "auto",
    "inherit",
    "50%",
];

const PROPERTIES: &[&str] = &[
    "width",
    "height",
    "min-width",
    "max-width",
    "min-height",
    "max-height",
    "margin",
    "margin-left",
    "padding",
    "padding-top",
    "border-width",
    "border-spacing",
    "font-size",
    "line-height",
    "letter-spacing",
    "word-spacing",
    "text-indent",
    "top",
    "left",
    "vertical-align",
    "flex-basis",
    "border-radius",
    "background-size",
];

/// One of the generated families, picked by `rng`.
pub fn any(rng: &mut Rng) -> String {
    match rng.below(5) {
        0 => deep_nesting(rng),
        1 => spans(rng),
        2 => giant_values(rng),
        3 => css_garbage(rng),
        _ => text_soup(rng),
    }
}

pub fn deep_nesting(rng: &mut Rng) -> String {
    let depth = *rng.pick(DEPTHS);
    let mixed = rng.one_in(3);
    let (open, close) = *rng.pick(UNITS);
    let mut out = String::from("<!doctype html>");
    let mut closes = Vec::new();
    for _ in 0..depth {
        let (open, close) = if mixed {
            *rng.pick(UNITS)
        } else {
            (open, close)
        };
        out.push_str(open);
        closes.push(close);
        if rng.one_in(50) {
            out.push_str("text <img src=\"");
            out.push_str(PLACEHOLDER);
            out.push_str("\" width=7> ");
        }
    }
    out.push_str("deep");
    // Closed in order, closed wrongly, or (formatting elements, the
    // adoption agency's case) not at all.
    match rng.below(3) {
        0 => closes.iter().rev().for_each(|c| out.push_str(c)),
        1 => closes.iter().for_each(|c| out.push_str(c)),
        _ => {}
    }
    out
}

pub fn spans(rng: &mut Rng) -> String {
    let rows = rng.between(1, 40);
    let columns = if rng.one_in(8) {
        rng.between(100, 2000)
    } else {
        rng.between(1, 12)
    };
    let mut out = String::from("<table border=1 cellspacing=2");
    if rng.one_in(2) {
        out.push_str(" style=\"table-layout:fixed;width:300px\"");
    }
    out.push('>');
    if rng.one_in(3) {
        out.push_str(&format!(
            "<colgroup><col span={}><col width={}></colgroup>",
            rng.pick(SPANS),
            rng.pick(SPANS)
        ));
    }
    for _ in 0..rows {
        out.push_str("<tr>");
        for _ in 0..columns {
            out.push_str(&format!(
                "<td colspan={} rowspan={} width={}>x</td>",
                rng.pick(SPANS),
                rng.pick(SPANS),
                rng.pick(SPANS)
            ));
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
    // Past `MAX_NODES`: a hundred thousand and more cells in one row.
    if rng.one_in(40) {
        out.push_str("<table><tr>");
        out.push_str(&"<td>c".repeat(rng.between(100_000, 150_000)));
    }
    out
}

pub fn giant_values(rng: &mut Rng) -> String {
    let size = *rng.pick(&[1 << 10, 1 << 16, 1 << 20, 3 << 20]);
    let filler = *rng.pick(&[
        "a", "a b ", "0", "9.", ";:", "\u{4e2d}", "&amp;", "<", "url(",
    ]);
    let value = filler.repeat(size / filler.len());
    match rng.below(8) {
        0 => format!("<div class=\"{value}\" id=\"{value}\">x</div><style>.a{{color:red}}</style>"),
        1 => format!("<div style=\"{value}\">x</div>"),
        2 => format!("<a href=\"{value}\">link</a><img src=\"{value}\" alt=\"{value}\">"),
        3 => format!("<table width=\"{value}\"><tr><td colspan=\"{value}\" bgcolor=\"{value}\">x"),
        4 => format!("<p>{value}</p>"),
        5 => format!(
            "<div{}>x</div>",
            (0..size / 16)
                .map(|i| format!(" a{i}=v"))
                .collect::<String>()
        ),
        6 => format!("<{value}>x</{value}><!--{value}-->"),
        _ => format!("<pre>{}</pre>", "line\n".repeat(size / 5)),
    }
}

pub fn css_garbage(rng: &mut Rng) -> String {
    let sheet = match rng.below(7) {
        0 => soup(rng, CSS, 400),
        1 => {
            let depth = *rng.pick(&[10, 31, 32, 33, 1000, 50_000]);
            format!(
                "{}p{{color:red}}{}",
                "@media screen{".repeat(depth),
                "}".repeat(depth)
            )
        }
        2 => {
            let depth = *rng.pick(&[10, 32, 33, 1000, 50_000]);
            format!(
                "p{{width:{}1px{}}}",
                "calc(".repeat(depth),
                ")".repeat(depth)
            )
        }
        3 => {
            let parts = *rng.pick(&[10, 64, 65, 1000, 20_000]);
            format!("{}{{color:red}}", "a.b#c[d] > e + f ~ ".repeat(parts / 6))
        }
        4 => (0..*rng.pick(&[100, 10_000, 10_001, 60_000]))
            .map(|i| format!(".c{i}{{color:red}}\n"))
            .collect(),
        5 => format!(
            "p{{color:red}}\n/*{}",
            "x".repeat(*rng.pick(&[1 << 20, 2 << 20]))
        ),
        _ => format!("a{{{}}}", "b:c;".repeat(*rng.pick(&[1000, 100_000]))),
    };
    let mut out = format!("<!doctype html><style>{sheet}</style>");
    out.push_str(&styled_page(rng));
    out
}

/// A page that reaches every layout mode, with hostile `style=` attributes.
fn styled_page(rng: &mut Rng) -> String {
    let declarations = |rng: &mut Rng| match rng.below(3) {
        0 => soup(rng, CSS, 40),
        1 => (0..rng.between(1, 6))
            .map(|_| format!("{}:{};", rng.pick(PROPERTIES), rng.pick(EXTREMES)))
            .collect::<String>(),
        _ => format!(
            "{}:{}",
            rng.pick(PROPERTIES),
            "9".repeat(*rng.pick(&[40, 400, 40_000]))
        ),
    };
    let long = if rng.one_in(10) {
        "a:b;".repeat(10_000)
    } else {
        String::new()
    };
    format!(
        "<table style=\"{}\"><tr><td style=\"{}\">text word-word <img src=\"{PLACEHOLDER}\" style=\"{}\">\
         <div style=\"float:left;{}\">f</div><span style=\"display:inline-block;{}\">ib</span>\
         <p style=\"{long}{}\">p</p></td><td style=\"{}\"><ul style=\"{}\"><li>x</ul></td></tr></table>",
        declarations(rng),
        declarations(rng),
        declarations(rng),
        declarations(rng),
        declarations(rng),
        declarations(rng),
        declarations(rng),
        declarations(rng),
    )
}

pub fn text_soup(rng: &mut Rng) -> String {
    const ODD: &[&str] = &[
        "\0",
        "\r",
        "\r\n",
        "\u{85}",
        "\u{feff}",
        "\u{fffe}",
        "\u{10ffff}",
        "\u{200b}",
        "\u{202e}",
        "\u{2066}",
        "\u{300}\u{301}\u{302}",
        "\u{4e2d}\u{6587}",
        "\u{645}\u{631}\u{62d}\u{628}\u{627}",
        "\u{1f468}\u{200d}\u{1f469}",
        "\u{ad}",
        "\u{a0}",
        "\t",
        "\u{c}",
        "\u{b}",
        "x",
        "word",
        "  ",
        "\n",
        "-",
        "/",
        "://",
    ];
    let mut out = String::new();
    for _ in 0..rng.between(1, 1500) {
        match rng.below(5) {
            0 => out.push_str(rng.pick(ODD)),
            1 => out.push_str(rng.pick(ENTITIES)),
            2 => out.push_str(rng.pick(TAGS)),
            3 => out.push_str(&rng.pick(ODD).repeat(rng.between(1, 1000))),
            _ => out.push(char::from_u32(rng.next() as u32 % 0x11_0000).unwrap_or('\u{fffd}')),
        }
    }
    out
}

fn soup(rng: &mut Rng, pool: &[&str], count: usize) -> String {
    (0..rng.between(1, count))
        .map(|_| *rng.pick(pool))
        .collect::<Vec<_>>()
        .join(if rng.one_in(2) { "" } else { " " })
}
