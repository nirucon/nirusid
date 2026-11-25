//! Compile the C++ shim against the system libsidplayfp found through
//! pkg-config and link it dynamically.
fn main() {
    println!("cargo:rerun-if-changed=shim/shim.cpp");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    let lib = match pkg_config::Config::new()
        .atleast_version("2.6")
        .cargo_metadata(false)
        .probe("libsidplayfp")
    {
        Ok(lib) => lib,
        Err(e) => {
            eprintln!(
                "\nNIRUSID needs the libsidplayfp development files (2.6 or newer):\n  \
                 Debian/Ubuntu: sudo apt install libsidplayfp-dev pkg-config g++\n  \
                 Arch:          sudo pacman -S libsidplayfp pkgconf gcc\n  \
                 Void:          sudo xbps-install libsidplayfp-devel pkg-config gcc\n\n{e}\n"
            );
            std::process::exit(1);
        }
    };
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .file("shim/shim.cpp")
        .flag_if_supported("-std=c++11")
        .flag_if_supported("-Wno-deprecated-declarations")
        .warnings(false);
    for path in &lib.include_paths {
        build.include(path);
    }
    build.compile("nirusidshim");
    // After the shim, so `--as-needed` keeps the library the shim uses.
    for path in &lib.link_paths {
        println!("cargo:rustc-link-search=native={}", path.display());
    }
    for name in &lib.libs {
        println!("cargo:rustc-link-lib={name}");
    }
}
