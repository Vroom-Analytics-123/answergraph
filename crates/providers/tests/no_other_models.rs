//! Story 1.3: the only model named anywhere in production request code is Muse Ember.

use std::fs;
use std::path::Path;

/// Every non-test source file of this workspace crate's dependencies and the other product crates.
fn production_sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for crate_dir in ["core", "providers", "sources", "api"] {
        collect(&root.join("crates").join(crate_dir).join("src"), &mut files);
    }
    files
}

fn collect(dir: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push((
                path.display().to_string(),
                fs::read_to_string(&path).unwrap(),
            ));
        }
    }
}

/// Every quoted string literal that starts with `muse-`: the model ids a request body could name.
fn model_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for quote in ['"', '\''] {
        let needle = format!("{quote}muse-");
        let mut rest = source;
        while let Some(at) = rest.find(&needle) {
            rest = &rest[at + 1..];
            let end = match rest[1..].find(quote) {
                Some(end) => end + 1,
                None => continue,
            };
            names.push(rest[..end].to_owned());
        }
    }
    names
}

#[test]
fn production_request_code_can_only_select_muse_ember() {
    let files = production_sources();
    assert!(files.len() >= 4, "the workspace crates were found");
    let named: Vec<_> = files
        .iter()
        .flat_map(|(file, source)| {
            model_names(source)
                .into_iter()
                .map(move |name| (file.clone(), name))
        })
        .collect();
    assert!(
        named.iter().any(|(_, name)| name == "muse-ember-1.0"),
        "the Ember client names the product model"
    );
    assert_eq!(
        named
            .iter()
            .map(|(_, name)| name.as_str())
            .filter(|name| *name != "muse-ember-1.0")
            .collect::<Vec<_>>(),
        Vec::<&str>::new(),
        "no other Muse model or fallback id appears in production code"
    );
}

#[test]
fn the_scanner_would_catch_a_fallback_model() {
    assert_eq!(
        model_names(r#"json!({"model": "muse-ember-1.0"})"#),
        ["muse-ember-1.0".to_owned()]
    );
    assert_eq!(
        model_names(r#"let fallback = 'muse-spark-1.3';"#),
        ["muse-spark-1.3".to_owned()]
    );
    // A literal split across `concat!` is still caught by its first fragment.
    assert_eq!(
        model_names("const MODEL: &str = concat!(\"muse-\", \"ember-1.0\");"),
        ["muse-".to_owned()]
    );
}
