use std::path::Path;
use std::sync::OnceLock;

/// The micro-fixtures' HTML, in name order, line endings normalised so a
/// seed means the same input on every OS.
pub fn all() -> &'static [(String, String)] {
    static FIXTURES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    FIXTURES.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/micro");
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        let mut found: Vec<(String, String)> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "html"))
            .map(|path| {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let html = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                (
                    name,
                    html.trim_start_matches('\u{feff}').replace("\r\n", "\n"),
                )
            })
            .collect();
        found.sort();
        assert!(!found.is_empty(), "no fixtures in {}", dir.display());
        found
    })
}
