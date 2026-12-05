use super::workspace::{TempDir, copy_tree};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use torchietto_model::json::{self, Json};

pub(crate) const CARD: &str = "partials/article-card.html";
pub(crate) const ARTICLE: &str = "content/articles/2026/09/10/tide-tables";
pub(crate) const BIN: &str = env!("CARGO_BIN_EXE_torchietto");

pub(crate) struct Site(TempDir);

impl Site {
    pub(crate) fn empty() -> Self {
        Self(TempDir::new().expect("create isolated workspace"))
    }

    pub(crate) fn journal() -> Self {
        let site = Self::empty();
        site.cli(&["init"]);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        copy_tree(&repo.join("tests/fixtures/journal"), site.root()).expect("copy journal fixture");
        fs::copy(
            repo.join("demo/content/articles/2026/08/26/welcome/cover.webp"),
            site.root().join(ARTICLE).join("cover.webp"),
        )
        .expect("copy journal cover");
        site
    }

    pub(crate) fn root(&self) -> &Path {
        &self.0.path
    }

    pub(crate) fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        let path = self.root().join(name);
        fs::create_dir_all(path.parent().expect("fixture path has a parent"))
            .expect("create fixture directories");
        fs::write(path, data).expect("write fixture file");
    }

    pub(crate) fn read(&self, name: &str) -> String {
        fs::read_to_string(self.root().join(name)).expect("read fixture file")
    }

    pub(crate) fn cli(&self, args: &[&str]) -> Json {
        self.expect_status(args, 0)
    }

    pub(crate) fn expect_status(&self, args: &[&str], code: i32) -> Json {
        let output = Command::new(BIN)
            .current_dir(self.root())
            .args(args)
            .arg("--json")
            .output()
            .expect("run the Torchietto CLI");
        let stdout = std::str::from_utf8(&output.stdout).expect("UTF-8 CLI output");
        assert_eq!(
            output.status.code(),
            Some(code),
            "{args:?}: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty(), "{args:?}: {:?}", output.stderr);
        let data = json::parse(stdout).expect("valid JSON response");
        assert_eq!(text(&data, &["schema"]), "torchietto.agent/v1");
        data
    }

    pub(crate) fn error(&self, args: &[&str]) -> String {
        text(&self.expect_status(args, 1), &["error", "message"]).replace('\\', "/")
    }

    pub(crate) fn write_body(&self, name: &str, body: &str) {
        let source = self.read(name);
        let (header, _) = source.split_once("\n+++\n").expect("fixture front matter");
        self.write(name, format!("{header}\n+++\n\n{body}"));
    }

    // Fixtures keep editable assignments on individual lines.
    pub(crate) fn set_toml(&self, name: &str, key: &str, literal: &str) {
        let source = self.read(name);
        let (table, body) = if name.ends_with(".md") {
            let (header, body) = source
                .strip_prefix("+++\n")
                .expect("fixture header")
                .split_once("\n+++\n")
                .expect("fixture body");
            (header, Some(body))
        } else {
            (source.as_str(), None)
        };
        let prefix = format!("{key} = ");
        let mut lines: Vec<_> = table.lines().collect();
        let assignment = format!("{prefix}{literal}");
        if let Some(line) = lines.iter_mut().find(|line| line.starts_with(&prefix)) {
            *line = &assignment;
        } else {
            lines.insert(0, &assignment);
        }
        let table = lines.join("\n");
        let text = match body {
            Some(body) => format!("+++\n{table}\n+++\n{body}"),
            None => format!("{table}\n"),
        };
        self.write(name, text);
    }
}

pub(crate) fn field<'a>(mut data: &'a Json, keys: &[&str]) -> &'a Json {
    for key in keys {
        data = data.get(key).expect("required response field");
    }
    data
}

pub(crate) fn text<'a>(data: &'a Json, keys: &[&str]) -> &'a str {
    field(data, keys).text().expect("text response field")
}

pub(crate) fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("read snapshot directory") {
            let path = entry.expect("read snapshot entry").path();
            if path.is_dir() {
                visit(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root)
                        .expect("entry under snapshot root")
                        .to_owned(),
                    fs::read(path).expect("read snapshot contents"),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

pub(crate) fn assert_fingerprint(digest: &str) {
    assert_eq!(digest.len(), 16, "{digest}");
    assert!(
        digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "{digest}"
    );
}
