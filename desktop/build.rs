//! Builds the shared C engine (../engine) and links it statically.
fn main() {
    let engine = "../engine";
    for path in ["CMakeLists.txt", "src", "include"] {
        println!("cargo:rerun-if-changed={engine}/{path}");
    }
    println!("cargo:rerun-if-changed=../third_party/transcribe.cpp/src");
    let out = cmake::Config::new(engine)
        .profile("Release")
        .define("TIPITI_BUILD_TOOLS", "OFF")
        .build_target("tipiti_engine")
        .build();
    let build = out.join("build");
    for dir in ["", "transcribe/src", "transcribe/ggml/src"] {
        println!(
            "cargo:rustc-link-search=native={}",
            build.join(dir).display()
        );
    }
    for lib in [
        "tipiti_engine",
        "tipiti_plan",
        "transcribe",
        "ggml",
        "ggml-cpu",
        "ggml-base",
    ] {
        println!("cargo:rustc-link-lib=static={lib}");
    }
    println!("cargo:rustc-link-lib=dylib=stdc++");
    println!("cargo:rustc-link-lib=dylib=m");
}
