use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

const REPOSITORY_ENV: &str = "EASY_QUICK_TEXT_PASTE_REPOSITORY";

fn main() {
    for path in ["assets", "Cargo.toml", "RELEASE_DATE"] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed={REPOSITORY_ENV}");

    match env::var(REPOSITORY_ENV) {
        Ok(url) if url.is_empty() => {}
        Ok(url) => assert!(
            is_github_repository(&url),
            "{REPOSITORY_ENV} must be https://github.com/<owner>/<repo>"
        ),
        Err(env::VarError::NotPresent) => {}
        Err(error) => panic!("invalid {REPOSITORY_ENV}: {error}"),
    }

    assert!(
        env::var("TARGET").as_deref() == Ok("x86_64-pc-windows-gnu"),
        "EasyQuickTextPaste must be built for x86_64-pc-windows-gnu with windres"
    );

    let version = env::var("CARGO_PKG_VERSION").expect("Cargo package version");
    let version_parts = [
        "CARGO_PKG_VERSION_MAJOR",
        "CARGO_PKG_VERSION_MINOR",
        "CARGO_PKG_VERSION_PATCH",
    ]
    .map(|field| {
        env::var(field)
            .expect("Cargo package version component")
            .parse::<u16>()
            .expect("Windows version components must fit in 16 bits")
    });
    let [major, minor, patch] = version_parts;
    let manifest_version = format!("{major}.{minor}.{patch}.0");
    let resource_version = format!("{major},{minor},{patch},0");
    let date = fs::read_to_string("RELEASE_DATE").expect("read RELEASE_DATE");
    let date = date.trim();
    assert!(
        date.len() == 10
            && date.bytes().enumerate().all(|(index, byte)| match index {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            }),
        "RELEASE_DATE must use YYYY-MM-DD"
    );

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let manifest = fs::read_to_string("assets/app.manifest")
        .expect("read application manifest template")
        .replace("@WINDOWS_VERSION@", &manifest_version);
    fs::write(out_dir.join("generated-app.manifest"), manifest)
        .expect("write generated application manifest");
    let resource_script = fs::read_to_string("assets/app.rc")
        .expect("read Windows resource template")
        .replace("@WINDOWS_VERSION@", &resource_version)
        .replace("@PACKAGE_VERSION@", &version)
        .replace("@RELEASE_DATE@", date);
    let resource_input = out_dir.join("generated-app.rc");
    fs::write(&resource_input, resource_script).expect("write generated Windows resource script");

    let resource = out_dir.join("quick-paste.res.o");
    let compiler = env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
    let status = Command::new(compiler)
        .args(["-I", "assets", "-I"])
        .arg(&out_dir)
        .args(["-O", "coff"])
        .arg(&resource_input)
        .arg("-o")
        .arg(&resource)
        .status()
        .expect("run windres to compile Windows resources");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg={}", resource.display());
}

fn is_github_repository(url: &str) -> bool {
    let Some((owner, repo)) = url
        .strip_prefix("https://github.com/")
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    !owner.is_empty()
        && !repo.is_empty()
        && !matches!(repo, "." | "..")
        && owner
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && repo
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}
