//! Builds the shared C engine (../engine) and links it statically.
fn main() {
    let engine = "../engine";
    for path in ["CMakeLists.txt", "src", "include"] {
        println!("cargo:rerun-if-changed={engine}/{path}");
    }
    println!("cargo:rerun-if-changed=../third_party/transcribe.cpp/src");
    let mut config = cmake::Config::new(engine);
    // Runs on any x86-64 with AVX2 (2013 on), not only on this machine. Each
    // one is named because a build cache keeps the values of an earlier choice.
    config.define("GGML_NATIVE", "OFF");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        for feature in ["SSE42", "AVX", "AVX2", "BMI2", "FMA", "F16C"] {
            config.define(format!("GGML_{feature}"), "ON");
        }
    }
    // The graphics card is 3 to 8 times faster than the processor (docs/motor.md).
    // The engine goes on without it when there is none or it fails.
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if mac {
        config.define("TRANSCRIBE_METAL", "ON");
        config.define("GGML_METAL_EMBED_LIBRARY", "ON");
    } else {
        config.define("TRANSCRIBE_VULKAN", "ON");
    }
    let out = config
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
    if mac {
        println!("cargo:rustc-link-lib=dylib=c++");
        println!(
            "cargo:rustc-link-search=native={}",
            build.join("transcribe/ggml/src/ggml-metal").display()
        );
        println!("cargo:rustc-link-lib=static=ggml-metal");
        // The engine's `@available` checks call a function that link-time
        // optimization drops from Rust's standard library.
        let runtime = std::process::Command::new("clang")
            .arg("--print-file-name=libclang_rt.osx.a")
            .output()
            .expect("clang, from Xcode");
        let runtime = String::from_utf8(runtime.stdout).expect("a path");
        println!("cargo:rustc-link-arg={}", runtime.trim());
        for framework in ["Accelerate", "Foundation", "Metal", "MetalKit"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    } else {
        println!(
            "cargo:rustc-link-search=native={}",
            build.join("transcribe/ggml/src/ggml-vulkan").display()
        );
        println!("cargo:rustc-link-lib=static=ggml-vulkan");
        println!("cargo:rustc-link-lib=dylib=vulkan");
        println!("cargo:rustc-link-lib=dylib=stdc++");
        println!("cargo:rustc-link-lib=dylib=m");
    }
}
