use super::activation::publish_locked;
use super::*;
use std::{fs, mem::DropGuard};
#[test]
fn modified_asset_cancels_staging_and_keeps_published_files()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("torchietto-asset-change-{}", std::process::id()));
    fs::create_dir(&root)?;
    let _cleanup = DropGuard::new(&root, |p| {
        let _ = fs::remove_dir_all(p);
    });
    crate::authoring::init(&root)?;
    let asset = root.join("site/assets/message.txt");
    fs::create_dir(root.join("site/assets"))?;
    fs::write(&asset, "previous")?;
    let snapshot = validate(&root)?;
    publish(&snapshot)?;
    fs::write(&asset, "modified")?;
    assert!(publish_locked(&snapshot).is_err());
    assert_eq!(
        fs::read_to_string(root.join("public/assets/site/message.txt"))?,
        "previous"
    );
    assert!(!root.join(".torchietto-stage").exists());
    let asset_changes = validate(&root)?;
    let config_path = root.join("site/config.toml");
    let config = fs::read_to_string(&config_path)?.replace(
        "title = \"My Torchietto\"",
        "title = \"Revised publication\"",
    );
    fs::write(config_path, config)?;
    build(&root)?;
    assert!(publish(&asset_changes).is_err());
    assert!(fs::read_to_string(root.join("public/index.html"))?.contains("Revised publication"));
    Ok(())
}
