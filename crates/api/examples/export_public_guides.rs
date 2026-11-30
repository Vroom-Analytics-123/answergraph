//! Write a public, read-only guide snapshot: published guide versions only, never operational or private data.
//!
//! `cargo run -p answergraph-api --example export_public_guides -- --input <private>/guides.db --output public-guides.db`
use answergraph_core::{AppendError, EventStore, NewEvent, guides};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut input, mut output) = (None, None);
    while let Some(flag) = args.next() {
        match (flag.as_str(), args.next()) {
            ("--input", value) => input = value.map(PathBuf::from),
            ("--output", value) => output = value.map(PathBuf::from),
            _ => usage("expected --input <path> --output <path>"),
        }
    }
    let (Some(input), Some(output)) = (input, output) else {
        usage("--input and --output are required");
    };
    if let Err(error) = export(&input, &output) {
        eprintln!("export_public_guides: {error}");
        std::process::exit(1);
    }
}

fn usage(reason: &str) -> ! {
    eprintln!("export_public_guides: {reason}");
    std::process::exit(2);
}

fn has_sqlite_header(path: &Path) -> Result<bool, String> {
    use std::io::Read;
    let mut header = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map(|()| &header == b"SQLite format 3\0")
        .map_err(|e| format!("read {path:?}: {e}"))
}

/// Copy every saved guide version into a new store; the private source is only ever read.
fn export(input: &Path, output: &Path) -> Result<(), String> {
    // EventStore would create a missing path, so existence is checked before it opens anything.
    if !input.is_file() {
        return Err(format!("input {input:?} is not a file"));
    }
    // EventStore only opens read-write and initializes what it opens, so refuse a blank or non-SQLite
    // file by its SQLite header first: the source is never touched by an open.
    // A short file is refused by length like a foreign one rather than surfacing a read error.
    let bad = format!("{input:?} is not a SQLite guide database");
    let source = match has_sqlite_header(input) {
        Ok(true) => EventStore::open(input).map_err(|e| format!("open {input:?}: {e}"))?,
        _ => return Err(bad),
    };
    let latest = guides::list(&source).map_err(|e| format!("read guides: {e}"))?;
    if latest.is_empty() {
        return Err(format!("{input:?} holds no guides"));
    }
    // `create_new` reserves the destination atomically, so a concurrent creator cannot be overwritten.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| format!("refusing to overwrite {output:?}: {e}"))?;
    let written = EventStore::open(output)
        .map_err(|e| format!("create {output:?}: {e}"))
        .and_then(|snapshot| {
            let written = write(&source, &latest, &snapshot);
            drop(snapshot);
            written
        });
    let versions = written.inspect_err(|_| drop(std::fs::remove_file(output)))?;
    println!("exported {versions} versions to {}", output.display());
    Ok(())
}

fn write(
    source: &EventStore,
    latest: &[guides::GuideVersion],
    snapshot: &EventStore,
) -> Result<usize, String> {
    let mut versions = 0;
    for guide in latest {
        for version in 1..=guide.version {
            let id = &guide.guide_id;
            let saved = guides::version(source, id, version)
                .map_err(|e| format!("read guide: {e}"))?
                .ok_or_else(|| format!("guide {id} is missing version {version}"))?;
            let event = NewEvent::new(
                "guide_version_published",
                serde_json::to_value(saved).map_err(|e| e.to_string())?,
            );
            let stream = format!("guide:{id}");
            let key = format!("public-export:{id}:{version}");
            match snapshot.append(&stream, Some(version - 1), vec![event], &key) {
                Ok(_) | Err(AppendError::Replayed(_)) => versions += 1,
                Err(error) => return Err(format!("write {id} v{version}: {error}")),
            }
        }
    }
    Ok(versions)
}

#[cfg(test)]
mod tests {
    //! CLI refusal contracts through `export`; `cargo test --workspace --examples` runs this target.
    use super::*;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    fn digest(path: &Path) -> [u8; 32] {
        Sha256::digest(std::fs::read(path).unwrap()).into()
    }

    fn guide_database(path: &Path) {
        let store = EventStore::open(path).unwrap();
        guides::create(&store, "g", json!({"ranking": {}}), "create").unwrap();
        guides::revise(
            &store,
            "g",
            1,
            json!({"ranking": {"best": "a"}}),
            "fix",
            None,
            "revise",
        )
        .unwrap();
        // Close the store so the file is at rest before its bytes are hashed.
        drop(store);
    }

    #[test]
    fn refuses_existing_output_without_touching_it() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("guides.db");
        guide_database(&input);
        let output = dir.path().join("public.db");
        std::fs::write(&output, b"keep me").unwrap();
        assert!(
            export(&input, &output)
                .unwrap_err()
                .contains("refusing to overwrite")
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
        // A public file never takes the place of its private source.
        let before = digest(&input);
        assert!(export(&input, &input).is_err());
        assert_eq!(digest(&input), before);
    }

    #[test]
    fn refuses_missing_empty_and_malformed_input_without_writing_a_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("fresh.db");
        for bad in [dir.path().join("absent.db"), dir.path().to_path_buf()] {
            assert!(export(&bad, &fresh).is_err(), "accepted {bad:?}");
            assert!(!fresh.exists(), "refused {bad:?} left {fresh:?}");
        }
        // Blank and non-SQLite files are refused before any open, so every one stays byte-identical.
        for (name, bytes) in [
            ("empty.db", &b""[..]),
            ("garbage.db", b"not sqlite at all"),
            ("zeros.db", &[0u8; 4096]),
            ("aio.db", b"SQLite format 3\0 but no pages"),
        ] {
            let bad = dir.path().join(name);
            std::fs::write(&bad, bytes).unwrap();
            let before = digest(&bad);
            assert!(export(&bad, &fresh).is_err(), "accepted {name}");
            assert_eq!(digest(&bad), before, "content of {name} changed");
            assert!(!fresh.exists(), "refused {name} left {fresh:?}");
        }
        // A valid store with events but no published guides exports nothing and reserves nothing.
        let events_only = dir.path().join("events-only.db");
        let store = EventStore::open(&events_only).unwrap();
        store
            .append(
                "build-request:x",
                None,
                vec![NewEvent::new(
                    "research_build_requested",
                    json!({"guide_id": "g"}),
                )],
                "build-request:x",
            )
            .unwrap();
        drop(store);
        assert!(export(&events_only, &fresh).is_err());
        assert!(!fresh.exists(), "an empty export reserved {fresh:?}");
    }

    #[test]
    fn exports_every_version_and_leaves_the_source_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("guides.db");
        guide_database(&input);
        let before = digest(&input);
        let output = dir.path().join("public.db");
        export(&input, &output).unwrap();
        assert_eq!(digest(&input), before);
        let source = EventStore::open(&input).unwrap();
        let public = EventStore::open(&output).unwrap();
        assert_eq!(
            guides::list(&public).unwrap(),
            guides::list(&source).unwrap()
        );
        assert!(
            public
                .read_all()
                .unwrap()
                .iter()
                .all(|e| e.event_type == "guide_version_published")
        );
    }
}
