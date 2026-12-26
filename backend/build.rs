//! Embeds the commit as `LOFT_COMMIT` for the updater, except in disposable Loft CI test builds.
use std::process::Command;

fn main() {
    // The voice engine is whisper.cpp where the feature is on, and never on a Mac (the feature adds nothing there).
    println!("cargo:rustc-check-cfg=cfg(whisper_engine)");
    if std::env::var_os("CARGO_FEATURE_WHISPER").is_some() && std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os != "macos") {
        println!("cargo:rustc-cfg=whisper_engine");
    }
    // Memory search by meaning (memory.rs) needs ONNX Runtime, which `ort` downloads ready-made at build time: only
    // for the platforms it has builds for. Elsewhere recall is keyword-only, and the build still works. Keep this list
    // in step with the `fastembed` target in Cargo.toml.
    println!("cargo:rustc-check-cfg=cfg(embedding_engine)");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let (os, arch, env) = (var("CARGO_CFG_TARGET_OS"), var("CARGO_CFG_TARGET_ARCH"), var("CARGO_CFG_TARGET_ENV"));
    let has_ort = match os.as_str() {
        "macos" => arch == "x86_64" || arch == "aarch64",
        "linux" => env == "gnu" && (arch == "x86_64" || arch == "aarch64"),
        "windows" => env == "msvc" && arch == "x86_64",
        _ => false,
    };
    if std::env::var_os("CARGO_FEATURE_EMBEDDINGS").is_some() && has_ort {
        println!("cargo:rustc-cfg=embedding_engine");
    }
    // Loft CI records the commit on the run. Its disposable test binaries can stay
    // fresh across unrelated commits, even when the checkout moves to a new HEAD.
    // Switching back to a regular build must restore the embedded commit.
    println!("cargo:rustc-check-cfg=cfg(loft_ci_test_build)");
    if var("PROFILE") == "debug" {
        println!("cargo:rerun-if-env-changed=LOFT_CI");
        println!("cargo:rerun-if-env-changed=LOFT_CI_TEST_BUILD");
        if var("LOFT_CI") == "1" && var("LOFT_CI_TEST_BUILD") == "1" {
            println!("cargo:rerun-if-changed=build.rs");
            println!("cargo:rustc-cfg=loft_ci_test_build");
            println!("cargo:rustc-env=LOFT_COMMIT=");
            return;
        }
    }
    let git = |args: &[&str]| Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    println!("cargo:rustc-env=LOFT_COMMIT={}", git(&["rev-parse", "HEAD"]).unwrap_or_default());
    // Rebuild when HEAD moves (a checkout, a pull), including from a worktree.
    if let Some(p) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={p}");
    }
    if let Some(p) = git(&["rev-parse", "--git-path", "refs/heads"]) {
        println!("cargo:rerun-if-changed={p}");
    }
}
