//! Build script of ceteris_mupdf: compiles MuPDF from `gpui/third_party/mupdf` (a git
//! submodule pinned to tag 1.28.6) with MSBuild, then the C shim in `native/shim.c` with
//! the `cc` crate, and links both statically.
//!
//! Key design:
//! * MuPDF is built once per configuration into a cache folder keyed by its version, the
//!   toolset and a hash of the overrides, so rebuilding this crate (or switching between
//!   debug and release) does not rebuild MuPDF. The cache sits in the cargo target folder
//!   (found by the CACHEDIR.TAG cargo writes there) unless `CETERIS_MUPDF_CACHE_DIR` names
//!   another folder, for example one shared by several worktrees.
//! * MuPDF's own .vcxproj files are used untouched; `native/mupdf-overrides.props` is
//!   injected with `ForceImportBeforeCppTargets` to move all output into the cache, drop
//!   OCR and barcodes, and set the feature defines below.
//! * The stamp file is written last, so an interrupted build resumes incrementally.
//!
//! Do not: write into the source tree, download anything, or fall back to prebuilt MuPDF
//! binaries (the NuGet ones are non commercial only).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// MuPDF compile time switches (see include/mupdf/fitz/config.h). Only PDF is opened, so the
/// other document handlers, JavaScript, OCR, barcodes and hyphenation are left out. Fonts:
/// TOFU drops the Noto fallback fonts for other scripts, TOFU_CJK_EXT drops CJK extension A
/// and the language specific Source Han fonts, TOFU_SIL drops Charis (EPUB only). The base 14
/// fonts and DroidSansFallback (CJK for PDFs that do not embed their fonts) stay.
const DEFINES: &[&str] = &[
    "OCR_DISABLED",
    "FZ_ENABLE_BARCODE=0",
    "FZ_ENABLE_XPS=0",
    "FZ_ENABLE_SVG=0",
    "FZ_ENABLE_CBZ=0",
    "FZ_ENABLE_IMG=0",
    "FZ_ENABLE_HTML=0",
    "FZ_ENABLE_HTML_ENGINE=0",
    "FZ_ENABLE_FB2=0",
    "FZ_ENABLE_MOBI=0",
    "FZ_ENABLE_EPUB=0",
    "FZ_ENABLE_OFFICE=0",
    "FZ_ENABLE_TXT=0",
    "FZ_ENABLE_MD=0",
    "FZ_ENABLE_OCR_OUTPUT=0",
    "FZ_ENABLE_DOCX_OUTPUT=0",
    "FZ_ENABLE_ODT_OUTPUT=0",
    "FZ_ENABLE_JS=0",
    "FZ_ENABLE_HYPHEN=0",
    "TOFU",
    "TOFU_CJK_EXT",
    "TOFU_SIL",
];

/// MuPDF's thirdparty submodules that libmupdf, libthirdparty, libharfbuzz and libextract
/// compile. The others (tesseract, leptonica, curl, freeglut, zxing-cpp, zint) are not needed.
const SUBMODULES: &[&str] = &[
    "brotli",
    "cmark-gfm",
    "extract",
    "freetype",
    "gumbo-parser",
    "harfbuzz",
    "jbig2dec",
    "lcms2",
    "libjpeg",
    "mujs",
    "openjpeg",
    "zlib",
];

fn main() {
    let manifest_dir = PathBuf::from(env_var("CARGO_MANIFEST_DIR"));
    let mupdf = manifest_dir.join("..").join("third_party").join("mupdf");
    let props_template = manifest_dir.join("native").join("mupdf-overrides.props");
    let shim = manifest_dir.join("native").join("shim.c");
    let version_h = mupdf.join("include").join("mupdf").join("fitz").join("version.h");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", props_template.display());
    println!("cargo:rerun-if-changed={}", shim.display());
    println!("cargo:rerun-if-changed={}", version_h.display());
    println!("cargo:rerun-if-env-changed=CETERIS_MUPDF_CACHE_DIR");

    // Same choice as src/lib.rs: these builds use hayro and need nothing from here.
    if env_var("CARGO_CFG_TARGET_OS") != "windows" || env::var_os("CARGO_FEATURE_HAYRO").is_some() {
        return;
    }

    let target = env_var("TARGET");
    if target != "x86_64-pc-windows-msvc" {
        panic!(
            "ceteris_mupdf: target {target} is not supported. The MuPDF build uses MSBuild and \
             platform/win32, so only x86_64-pc-windows-msvc works. Next step: build on Windows x64 \
             with the MSVC toolchain, or add a make based build for this target."
        );
    }
    check_sources(&mupdf);

    let version = read_version(&version_h);
    let (msbuild, toolset) = find_msbuild();
    let template = fs::read_to_string(&props_template).unwrap_or_else(|e| {
        panic!("ceteris_mupdf: reading {} failed: {e}", props_template.display())
    });
    let props = template.replace("@DEFINES@", &DEFINES.join(";"));
    let key = format!("mupdf-{version}-x64-{toolset}-{:016x}", fnv1a(props.as_bytes()));
    let out = cache_root().join(key);
    let lib_dir = out.join("lib");
    let stamp = out.join("built.stamp");
    if !stamp.exists() {
        build_mupdf(&mupdf, &out, &props, &msbuild, &toolset, &stamp);
    }
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    // -bundle: libmupdf.lib holds every font and library (well over 100 MB); copying it into
    // the rlib on every build would cost more than it saves. Dependents link it from the
    // search path above, which cargo passes on to them.
    println!("cargo:rustc-link-lib=static:-bundle=libmupdf");
    // fz_memrnd (source/fitz/random.c) uses the CryptoAPI.
    println!("cargo:rustc-link-lib=advapi32");
    println!("cargo:root={}", out.display());

    let mut shim_build = cc::Build::new();
    shim_build.file(&shim).include(mupdf.join("include")).static_crt(false).warnings(true);
    for define in DEFINES {
        match define.split_once('=') {
            Some((name, value)) => shim_build.define(name, Some(value)),
            None => shim_build.define(define, None),
        };
    }
    shim_build.compile("ceteris_mupdf_shim");
}

fn env_var(name: &str) -> String {
    env::var(name).unwrap_or_else(|e| {
        panic!("ceteris_mupdf: env {name} is not set ({e}); cargo sets it for build scripts")
    })
}

/// Fails with the exact command when the submodule or one of its needed submodules is missing.
fn check_sources(mupdf: &Path) {
    let fix = "Next step: from the repository root run\n  git submodule update --init --depth 1 gpui/third_party/mupdf\n  \
               git -C gpui/third_party/mupdf submodule update --init --depth 1 thirdparty/brotli \
               thirdparty/cmark-gfm thirdparty/extract thirdparty/freetype thirdparty/gumbo-parser \
               thirdparty/harfbuzz thirdparty/jbig2dec thirdparty/lcms2 thirdparty/libjpeg \
               thirdparty/mujs thirdparty/openjpeg thirdparty/zlib";
    if !mupdf.join("platform").join("win32").join("libmupdf.vcxproj").exists() {
        panic!(
            "ceteris_mupdf: MuPDF sources not found at {}. Possible causes: the submodule was never \
             initialised, or the checkout was made without submodules. {fix}",
            mupdf.display()
        );
    }
    for name in SUBMODULES {
        let dir = mupdf.join("thirdparty").join(name);
        let empty = fs::read_dir(&dir).map(|mut d| d.next().is_none()).unwrap_or(true);
        if empty {
            panic!(
                "ceteris_mupdf: MuPDF's submodule thirdparty/{name} is empty at {}. Possible causes: \
                 only the top MuPDF submodule was initialised, or a shallow update was interrupted. {fix}",
                dir.display()
            );
        }
    }
}

fn read_version(version_h: &Path) -> String {
    let text = fs::read_to_string(version_h)
        .unwrap_or_else(|e| panic!("ceteris_mupdf: reading {} failed: {e}", version_h.display()));
    text.lines()
        .find_map(|line| line.strip_prefix("#define FZ_VERSION \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| {
            panic!(
                "ceteris_mupdf: no FZ_VERSION line in {}. Possible causes: a MuPDF version with a \
                 different header layout. Next step: check out tag 1.28.6 in gpui/third_party/mupdf.",
                version_h.display()
            )
        })
        .to_string()
}

/// The folder that holds MuPDF builds: CETERIS_MUPDF_CACHE_DIR, or `ceteris-mupdf` in the
/// cargo target folder (the nearest ancestor of OUT_DIR with cargo's CACHEDIR.TAG).
fn cache_root() -> PathBuf {
    if let Ok(dir) = env::var("CETERIS_MUPDF_CACHE_DIR") {
        return PathBuf::from(dir);
    }
    let out_dir = PathBuf::from(env_var("OUT_DIR"));
    out_dir
        .ancestors()
        .find(|dir| dir.join("CACHEDIR.TAG").exists())
        .map(|target| target.join("ceteris-mupdf"))
        .unwrap_or_else(|| {
            panic!(
                "ceteris_mupdf: no cargo target folder (with CACHEDIR.TAG) above OUT_DIR {}. \
                 Possible causes: an unusual build-dir layout. Next step: set CETERIS_MUPDF_CACHE_DIR \
                 to a folder for the MuPDF build.",
                out_dir.display()
            )
        })
}

/// MSBuild.exe and the platform toolset of the newest Visual Studio with the x64 C++ tools.
fn find_msbuild() -> (PathBuf, String) {
    let program_files = env_var("ProgramFiles(x86)");
    let vswhere =
        PathBuf::from(program_files).join(r"Microsoft Visual Studio\Installer\vswhere.exe");
    let query = |args: &[&str]| -> String {
        let output = Command::new(&vswhere)
            .args(["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64"])
            .args(args)
            .output()
            .unwrap_or_else(|e| {
                panic!(
                    "ceteris_mupdf: running {} failed: {e}. Possible causes: Visual Studio or its \
                     installer is missing. Next step: install Visual Studio 2022 (or later) with the \
                     'Desktop development with C++' workload.",
                    vswhere.display()
                )
            });
        String::from_utf8_lossy(&output.stdout).lines().next().unwrap_or("").trim().to_string()
    };
    let msbuild = query(&["-find", r"MSBuild\**\Bin\amd64\MSBuild.exe"]);
    let version = query(&["-property", "installationVersion"]);
    if msbuild.is_empty() || version.is_empty() {
        panic!(
            "ceteris_mupdf: vswhere found no Visual Studio with the x64 C++ tools and MSBuild. \
             Possible causes: only Build Tools without MSBuild, or the C++ workload is missing. \
             Next step: install the 'Desktop development with C++' workload."
        );
    }
    let toolset = match version.split('.').next() {
        Some("16") => "v142",
        Some("17") => "v143",
        Some("18") => "v145",
        _ => panic!(
            "ceteris_mupdf: Visual Studio {version} has no known platform toolset name. Next step: \
             add its major version to find_msbuild in gpui/ceteris_mupdf/build.rs."
        ),
    };
    (PathBuf::from(msbuild), toolset.to_string())
}

fn build_mupdf(mupdf: &Path, out: &Path, props: &str, msbuild: &Path, toolset: &str, stamp: &Path) {
    fs::create_dir_all(out)
        .unwrap_or_else(|e| panic!("ceteris_mupdf: creating {} failed: {e}", out.display()));
    let props_path = out.join("mupdf-overrides.props");
    fs::write(&props_path, props)
        .unwrap_or_else(|e| panic!("ceteris_mupdf: writing {} failed: {e}", props_path.display()));
    let log = out.join("msbuild.log");
    let win32 = mupdf.join("platform").join("win32");
    // MSBuild wants absolute folders ending in a backslash.
    let out_abs = fs::canonicalize(out)
        .unwrap_or_else(|e| panic!("ceteris_mupdf: resolving {} failed: {e}", out.display()));
    let out_arg = format!("{}\\", strip_verbatim(&out_abs));
    let win32_abs = fs::canonicalize(&win32)
        .unwrap_or_else(|e| panic!("ceteris_mupdf: resolving {} failed: {e}", win32.display()));
    let props_abs = fs::canonicalize(&props_path).unwrap_or_else(|e| {
        panic!("ceteris_mupdf: resolving {} failed: {e}", props_path.display())
    });
    let started = Instant::now();
    let status = Command::new(msbuild)
        .current_dir(&win32_abs)
        .arg("libmupdf.vcxproj")
        .args(["/nologo", "/m", "/v:minimal", "/p:Configuration=Release", "/p:Platform=x64"])
        .arg(format!("/p:PlatformToolset={toolset}"))
        .arg("/p:WholeProgramOptimization=false")
        .arg(format!("/p:SolutionDir={}\\", strip_verbatim(&win32_abs)))
        .arg(format!("/p:ForceImportBeforeCppTargets={}", strip_verbatim(&props_abs)))
        .arg(format!("/p:CeterisMupdfOut={out_arg}"))
        .arg(format!("/flp:logfile={};verbosity=normal", strip_verbatim(&log)))
        .arg("/fl")
        .status()
        .unwrap_or_else(|e| panic!("ceteris_mupdf: starting {} failed: {e}", msbuild.display()));
    let lib = out.join("lib").join("libmupdf.lib");
    if !status.success() || !lib.exists() {
        let tail = fs::read_to_string(&log)
            .map(|text| {
                let errors: Vec<&str> = text
                    .lines()
                    .filter(|l| l.contains(": error ") || l.contains(": fatal error "))
                    .take(30)
                    .collect();
                errors.join("\n")
            })
            .unwrap_or_default();
        panic!(
            "ceteris_mupdf: MSBuild of MuPDF failed ({status}; libmupdf.lib present: {}). Possible \
             causes: a missing thirdparty submodule, a toolset or Windows SDK that is not installed, \
             or a change in MuPDF's projects. Next step: read {} (first errors below).\n{tail}",
            lib.exists(),
            log.display()
        );
    }
    let seconds = started.elapsed().as_secs();
    fs::write(stamp, format!("built in {seconds} s\n"))
        .unwrap_or_else(|e| panic!("ceteris_mupdf: writing {} failed: {e}", stamp.display()));
    println!(
        "cargo:warning=ceteris_mupdf: built MuPDF from source in {seconds} s into {}",
        out.display()
    );
}

/// canonicalize gives `\\?\C:\...`; MSBuild and cl do not accept that prefix.
fn strip_verbatim(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(text)
}

/// FNV-1a: a hash that stays the same across Rust releases (DefaultHasher does not promise that).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
