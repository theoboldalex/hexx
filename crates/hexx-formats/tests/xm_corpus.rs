//! Reads, saves and re-reads every XM file in the test corpus (tests/corpus/README.md):
//! the committed modules, OpenMPT's tests and `private/` when present. Fetch OpenMPT's
//! with `scripts/fetch-openmpt-tests.sh`; without them that part is skipped, unless
//! `HEXX_CORPUS=required` is set, as the CI corpus job does.

use hexx_formats::xm;
use std::path::{Path, PathBuf};

fn xm_files(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xm")))
        .collect();
    files.sort();
    Some(files)
}

#[test]
fn every_xm_reads_and_survives_a_save() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files = xm_files(&corpus).unwrap();
    match xm_files(&corpus.join("openmpt")) {
        Some(openmpt) => {
            assert_eq!(openmpt.len(), 81, "the manifest lists 81 XM files");
            files.extend(openmpt);
        }
        None if std::env::var("HEXX_CORPUS").as_deref() == Ok("required") => {
            panic!("no OpenMPT corpus")
        }
        None => eprintln!("skipped OpenMPT's tests: run scripts/fetch-openmpt-tests.sh"),
    }
    files.extend(xm_files(&corpus.join("private")).unwrap_or_default());

    let mut failures = Vec::new();
    for path in &files {
        let name = path.strip_prefix(&corpus).unwrap().display();
        let loaded = match xm::read(&std::fs::read(path).unwrap()) {
            Ok(loaded) => loaded,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        for w in &loaded.warnings {
            println!("{name}: {w}");
        }
        let saved = xm::write(&loaded.song).unwrap();
        match xm::read(&saved) {
            Ok(again) if again.song == loaded.song && again.warnings.is_empty() => {}
            Ok(again) if again.song == loaded.song => {
                failures.push(format!("{name}: re-read warned {:?}", again.warnings))
            }
            Ok(_) => failures.push(format!("{name}: the song changed in a save")),
            Err(e) => failures.push(format!("{name}: can't re-read the saved file: {e}")),
        }
    }
    println!("{} files", files.len());
    assert!(
        failures.is_empty(),
        "{} of {} files failed:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}
