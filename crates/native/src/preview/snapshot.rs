//! A validated generation, backed by a single private file that the OS releases
//! when the last reader closes it, including on process termination.
use crate::{Publication, assets::Blob, fsutil::Result};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    hash::{BuildHasher, RandomState},
    io::{self, Read, Seek, SeekFrom, Write},
    ops::Range,
    sync::Mutex,
};
use torchietto_model::decode;
use torchietto_theme::escape;

pub(super) struct Snapshot {
    pub(super) id: String,
    pub(super) base: String,
    decoded_base: String,
    files: BTreeMap<String, Range<u64>>,
    data: Mutex<File>,
}

fn private_file() -> io::Result<(File, String)> {
    private_file_in(&std::env::temp_dir(), &mut || {
        format!(
            "{:016x}",
            RandomState::new().hash_one(std::time::SystemTime::now())
        )
    })
}
fn private_file_in(
    dir: &std::path::Path,
    next_id: &mut dyn FnMut() -> String,
) -> io::Result<(File, String)> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x04000000;
        options
            .share_mode(0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    loop {
        let id = next_id();
        let path = dir.join(format!("torchietto-preview-{id}"));
        match options.open(&path) {
            Ok(file) => {
                #[cfg(not(windows))]
                std::fs::remove_file(path)?;
                return Ok((file, id));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn decoded_path(path: &str) -> Option<String> {
    path.split('/')
        .map(decode)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()
        .map(|s| s.join("/"))
}

impl Snapshot {
    pub(super) fn freeze(publication: Publication) -> Result<Self> {
        let (base, sources) = publication.into_preview_files();
        Self::from_files(base, sources, private_file())
    }
    pub(super) fn from_files(
        base: String,
        sources: impl IntoIterator<Item = (String, Blob)>,
        storage: io::Result<(File, String)>,
    ) -> Result<Self> {
        Self::write_snapshot(base, &mut sources.into_iter(), storage)
    }

    fn write_snapshot(
        base: String,
        sources: &mut dyn Iterator<Item = (String, Blob)>,
        storage: io::Result<(File, String)>,
    ) -> Result<Self> {
        let decoded_base = decoded_path(&base).ok_or("invalid preview base path")?;
        let (mut data, id) =
            storage.map_err(|e| format!("creating private preview snapshot: {e}"))?;
        let tag = format!(
            "<script defer src=\"/.torchietto-preview.js?v={id}\" data-base=\"{}\"></script>",
            escape(&base)
        );
        let mut files = BTreeMap::new();
        let mut offset = 0;
        for (name, source) in sources {
            // Generated pages get a reload client; author-supplied downloads retain their bytes.
            let size = if name.ends_with(".html")
                && let Blob::Bytes(bytes) = &source
            {
                let pos = bytes
                    .windows(7)
                    .rposition(|w| w.eq_ignore_ascii_case(b"</body>"))
                    .unwrap_or(bytes.len());
                data.write_all(&bytes[..pos])
                    .and_then(|_| data.write_all(tag.as_bytes()))
                    .and_then(|_| data.write_all(&bytes[pos..]))
                    .map_err(|e| format!("preview snapshot {name}: {e}"))?;
                (bytes.len() + tag.len()) as u64
            } else {
                source.copy(&mut data)?;
                source.len()
            };
            files.insert(name, offset..offset + size);
            offset += size;
        }
        Ok(Self {
            id,
            base,
            decoded_base,
            files,
            data: Mutex::new(data),
        })
    }

    pub(super) fn logical_path(&self, uri: &str) -> Option<String> {
        let path = decoded_path(uri)?;
        let logical = path.strip_prefix(&self.decoded_base)?;
        (logical.is_empty() || logical.starts_with('/')).then(|| logical.to_owned())
    }

    pub(super) fn range(&self, name: &str) -> Option<Range<u64>> {
        self.files.get(name).cloned()
    }

    pub(super) fn send(&self, mut range: Range<u64>, to: &mut impl Write) -> io::Result<()> {
        let mut buf = [0; 32768];
        while range.start < range.end {
            let count = (range.end - range.start).min(buf.len() as u64) as usize;
            {
                let mut file = self.data.lock().map_err(super::lock_error)?;
                file.seek(SeekFrom::Start(range.start))?;
                file.read_exact(&mut buf[..count])?;
            }
            to.write_all(&buf[..count])?;
            range.start += count as u64;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/preview_snapshot.rs"]
mod tests;
