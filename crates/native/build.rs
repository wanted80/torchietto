//! Bundle files in sorted order so one executable can initialize and render a site.
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
};
fn inventory(root: &Path, dir: &Path, out: &mut fs::File) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if e.file_type()?.is_dir() {
            inventory(root, &p, out)?
        } else if e.file_type()?.is_file() {
            let name = p
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_string_lossy()
                .replace('\\', "/");
            writeln!(out, "({name:?},include_bytes!({:?})),", p.canonicalize()?)?
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut file = fs::File::create(Path::new(&env::var("OUT_DIR")?).join("resources.rs"))?;
    for name in ["theme", "starter"] {
        let path = Path::new("resources").join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            file,
            "/// Embedded {name} files indexed by their relative paths.\npub const {}: &[(&str,&[u8])] = &[",
            name.to_uppercase()
        )?;
        inventory(&path, &path, &mut file)?;
        writeln!(file, "];")?
    }
    Ok(())
}
