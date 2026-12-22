//! Reads every XM file in OpenMPT's test suite (tests/corpus). Fetch them with
//! `scripts/fetch-openmpt-tests.sh`; without them this test is skipped, unless
//! `HEXX_CORPUS=required` is set, as the CI corpus job does.

use hexx_formats::xm;
use std::path::Path;

#[test]
fn reads_every_openmpt_xm() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/openmpt");
    let mut files: Vec<_> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "xm"))
            .collect(),
        Err(_) if std::env::var("HEXX_CORPUS").as_deref() != Ok("required") => {
            eprintln!("skipped: no corpus at {}", dir.display());
            return;
        }
        Err(e) => panic!("no corpus at {}: {e}", dir.display()),
    };
    files.sort();
    assert_eq!(files.len(), 81, "the manifest lists 81 XM files");

    let mut failures = Vec::new();
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        match xm::read(&data) {
            Ok(loaded) => {
                loaded.song.validate().unwrap();
                for w in &loaded.warnings {
                    println!("{name}: {w}");
                }
            }
            Err(e) => failures.push(format!("{name}: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} files failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
