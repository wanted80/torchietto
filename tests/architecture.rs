//! Verify the resolved Cargo dependency graph against the workspace layers.
use std::{
    collections::{BTreeMap, BTreeSet},
    process::Command,
};
use torchietto_model::json::{self, Json};

#[test]
fn resolved_dependencies_respect_the_workspace_layers() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version=1",
            "--all-features",
            "--locked",
            "--offline",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let graph = json::parse(std::str::from_utf8(&output.stdout)?)?;
    let members = graph.get("workspace_members")?.list()?;
    let mut names = BTreeMap::new();
    for package in graph.get("packages")?.list()? {
        let name = package.get("name")?.text()?;
        if members.contains(package.get("id")?) {
            assert_eq!(
                package.get("source")?,
                &Json::Null,
                "external dependency {name}"
            );
        }
        names.insert(package.get("id")?.text()?, name);
    }
    let mut actual = BTreeMap::new();
    for node in graph.get("resolve")?.get("nodes")?.list()? {
        if !members.contains(node.get("id")?) {
            continue;
        }
        let package = names[node.get("id")?.text()?];
        let mut deps = BTreeSet::new();
        for edge in node.get("deps")?.list()? {
            let dependency = names[edge.get("pkg")?.text()?];
            for kind in edge.get("dep_kinds")?.list()? {
                let kind = kind.get("kind")?;
                let kind = if *kind == Json::Null {
                    "normal"
                } else {
                    kind.text()?
                };
                deps.insert((dependency, kind));
            }
        }
        assert!(actual.insert(package, deps).is_none());
    }
    let expected = BTreeMap::from([
        (
            "torchietto",
            BTreeSet::from([("torchietto-native", "normal"), ("torchietto-model", "dev")]),
        ),
        ("torchietto-model", BTreeSet::new()),
        (
            "torchietto-theme",
            BTreeSet::from([("torchietto-model", "normal")]),
        ),
        (
            "torchietto-native",
            BTreeSet::from([
                ("torchietto-model", "normal"),
                ("torchietto-theme", "normal"),
                ("toml", "normal"),
            ]),
        ),
    ]);
    assert_eq!(actual, expected);
    Ok(())
}
