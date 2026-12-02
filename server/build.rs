//! Builds the WASM engine before the server, so that one `cargo build` or `cargo install`
//! makes the whole program. The engine goes to its own target directory, because the
//! outer cargo holds a lock on the usual one.

use std::env;
use std::path::PathBuf;
use std::process::Command;

const TARGET: &str = "wasm32-unknown-unknown";

fn build(engine: &PathBuf, target_dir: &PathBuf) -> (bool, String) {
    let output = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["build", "--release", "--target", TARGET, "--manifest-path"])
        .arg(engine.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir)
        // Flags meant for the server build must not reach the engine build.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("RUSTFLAGS")
        .output()
        .expect("cannot run cargo");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn main() {
    let engine = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../engine");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", engine.join("src").display());
    println!("cargo:rerun-if-changed={}", engine.join("Cargo.toml").display());

    let target_dir = out.join("engine");
    let (mut ok, mut errors) = build(&engine, &target_dir);
    if !ok && errors.contains(TARGET) {
        // The usual cause: the WASM target is not installed yet. Add it and try again.
        let added = Command::new("rustup").args(["target", "add", TARGET]).status().map(|status| status.success()).unwrap_or(false);
        if added {
            (ok, errors) = build(&engine, &target_dir);
        }
    }
    if !ok {
        panic!("could not build the WASM engine. If the target is missing, run: rustup target add {TARGET}\n{errors}");
    }
    let built = target_dir.join(TARGET).join("release/streamview_engine.wasm");
    std::fs::copy(&built, out.join("streamview_engine.wasm")).expect("the engine build made no .wasm file");

    // The page and the engine also go into the program compressed. A browser that accepts
    // gzip gets these, which are about a third of the size. The fonts are compressed already.
    let page = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("ui/index.html");
    println!("cargo:rerun-if-changed={}", page.display());
    for (from, to) in [(page, "index.html.gz"), (out.join("streamview_engine.wasm"), "streamview_engine.wasm.gz")] {
        let bytes = std::fs::read(&from).expect("cannot read a file to compress");
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut encoder, &bytes).expect("cannot compress");
        std::fs::write(out.join(to), encoder.finish().expect("cannot compress")).expect("cannot write the compressed file");
    }
}
