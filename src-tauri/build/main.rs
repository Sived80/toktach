mod icon;
mod notices;

use std::env::var;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;

/// What the pages may ask. Each page is given only its own in capabilities/.
const COMMANDS: &[&str] = &[
    "start",
    "fit",
    "open_dashboard",
    "bar_menu",
    "keep",
    "link",
    "export",
    "read",
    "startup",
    "update",
];
const DRAWING: &str = "../assets/icon.svg";
/// What enters the program, written by tools/components.py.
const COMPONENTS: &str = "page/host/about.js";
const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn write_icons() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={DRAWING}");
    println!("cargo:rerun-if-changed=build");
    let svg = fs::read_to_string(DRAWING)?;
    let (side, shapes) = icon::shapes(&svg).ok_or("the icon is not made of filled polygons")?;
    let pictures = SIZES.map(|size| (size, icon::png(side, &shapes, size)));
    fs::create_dir_all("gen/icons")?;
    fs::write("gen/icons/icon.ico", icon::ico(&pictures))?;
    fs::write("gen/icons/icon.png", &pictures[SIZES.len() - 1].1)?;
    Ok(())
}

/// What a command of the compiler says.
fn answer(program: &str, arguments: &[&str]) -> Result<Vec<u8>, Box<dyn Error>> {
    let output = Command::new(var(program)?).args(arguments).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into())
    }
}

/// The installer carries these files beside the program.
fn write_licenses() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={COMPONENTS}");
    println!("cargo:rerun-if-changed=../Cargo.lock");
    let target = var("TARGET")?;
    let format = ["metadata", "--locked", "--format-version", "1"];
    let known = answer(
        "CARGO",
        &[&format[..], &["--filter-platform", &target]].concat(),
    )?;
    let list = fs::read_to_string(COMPONENTS)?;
    let packages = notices::packages(&serde_json::from_slice(&known)?, &list);
    let packages = packages.ok_or("the packages cannot be read")?;
    fs::write("gen/licenses.txt", notices::text(&packages)?)?;
    // The standard library is in the program too, and comes with its own page.
    let compiler = String::from_utf8(answer("RUSTC", &["--print", "sysroot"])?)?;
    let library = Path::new(compiler.trim()).join("share/doc/rust/COPYRIGHT-library.html");
    fs::write("gen/rust-library.html", fs::read(library)?)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    write_icons()?;
    write_licenses()?;
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))?;
    Ok(())
}
