//! Reads each XM file given and saves it with Hexx into a folder, under the same name.
//! CI uses it to check that other players read our files (scripts/check-libopenmpt.sh).
//!
//! cargo run -p hexx-formats --example resave -- OUT_DIR FILE...

use hexx_formats::xm;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let out = PathBuf::from(args.next().expect("usage: resave OUT_DIR FILE..."));
    std::fs::create_dir_all(&out).unwrap();
    for path in args.map(PathBuf::from) {
        let loaded = xm::read(&std::fs::read(&path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        std::fs::write(
            out.join(path.file_name().unwrap()),
            xm::write(&loaded.song).unwrap(),
        )
        .unwrap();
    }
}
