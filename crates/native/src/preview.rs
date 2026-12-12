mod http;
mod snapshot;

use crate::{fsutil::*, publication::validate_site, terminal};
use snapshot::Snapshot;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io,
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};
use torchietto_model::json::{Json, object};

const WATCH_INTERVAL: Duration = Duration::from_millis(200);
const MAX_CONNECTIONS: usize = 64;
const MAX_EVENT_STREAMS: usize = 32;

struct State {
    site: Arc<Snapshot>,
    revision: u64,
    error: Option<String>,
}

impl State {
    fn message(&self) -> String {
        object([
            ("version", self.site.id.as_str().into()),
            ("base", self.site.base.as_str().into()),
            (
                "error",
                self.error.as_deref().map_or(Json::Null, Into::into),
            ),
        ])
        .to_string()
    }
}

struct Preview {
    state: Mutex<State>,
    changed: Condvar,
    connections: AtomicUsize,
    event_streams: AtomicUsize,
}

fn stamp(root: &Path) -> Result<u64> {
    crate::catalog::collections(root)?;
    let mut h = DefaultHasher::new();
    for name in [
        "content/pages",
        "content/articles",
        "site/theme",
        "site/assets",
        "site/src",
        "site/config.toml",
        "site/site.css",
        "site/site.js",
        "site/favicon.svg",
        "site/favicon.ico",
    ] {
        let input = path(root, name)?;
        if !at(&input, input.try_exists())? {
            continue;
        }
        let mut pending = vec![input];
        while let Some(file) = pending.pop() {
            file.hash(&mut h);
            let m = at(&file, file.symlink_metadata())?;
            if m.is_dir() {
                for (name, _) in entries(&file)? {
                    pending.push(file.join(name));
                }
                continue;
            }
            m.len().hash(&mut h);
            at(&file, m.modified())?.hash(&mut h);
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                (m.ino(), m.ctime(), m.ctime_nsec()).hash(&mut h);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                m.creation_time().hash(&mut h);
            }
        }
    }
    Ok(h.finish())
}

struct Watcher {
    observed: Result<u64>,
    pending: bool,
}
impl Watcher {
    fn settled(&mut self, next: Result<u64>) -> bool {
        if next != self.observed {
            self.observed = next;
            self.pending = true;
            return false;
        }
        self.pending
    }
    fn complete(&mut self, preview: &Preview, after: Result<u64>, result: Result<Snapshot>) {
        // A later save must settle before this generation can be announced.
        if after != self.observed {
            self.observed = after;
            return;
        }
        self.pending = false;
        let mut state = preview
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match result {
            Ok(site) => {
                state.site = Arc::new(site);
                state.error = None;
                terminal::preview_rebuilt();
            }
            Err(error) => {
                if state.error.as_deref() == Some(error.message()) {
                    return;
                }
                terminal::preview_failed(&error);
                state.error = Some(error.into_message());
            }
        }
        state.revision += 1;
        preview.changed.notify_all();
    }
}

fn spawn(name: &str, task: impl FnOnce() + Send + 'static) -> Result<()> {
    spawn_result(name, thread::Builder::new().name(name.into()).spawn(task))
}
fn spawn_result<T>(name: &str, result: io::Result<T>) -> Result<()> {
    result
        .map(|_| ())
        .map_err(|e| format!("starting {name}: {e}").into())
}
struct Connection(Arc<Preview>);
impl Drop for Connection {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::Relaxed);
    }
}
fn accept_connections(
    streams: &mut dyn Iterator<Item = io::Result<TcpStream>>,
    preview: &Arc<Preview>,
    start: &mut dyn FnMut(TcpStream, Connection) -> Result<()>,
) -> Result<()> {
    for stream in streams {
        let mut stream = stream.map_err(io_message)?;
        if preview.connections.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            http::busy(&mut stream);
            continue;
        }
        preview.connections.fetch_add(1, Ordering::Relaxed);
        if let Err(error) = start(stream, Connection(Arc::clone(preview))) {
            terminal::preview_warning(&error);
        }
    }
    Ok(())
}
fn io_message(error: io::Error) -> String {
    error.to_string()
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> io::Error {
    io::Error::other("preview lock poisoned")
}

pub(crate) fn run(root: &Path, host: &str, port: u16) -> Result<()> {
    let listener = TcpListener::bind((host, port)).map_err(|e| format!("{host}:{port}: {e}"))?;
    let root = at(root, root.canonicalize())?;
    let initial = stamp(&root)?;
    let site = Snapshot::freeze(validate_site(&root)?)?;
    terminal::preview_started(&format!(
        "http://{}{}/",
        listener.local_addr().map_err(io_message)?,
        site.base
    ))
    .map_err(terminal::output_error)?;
    let preview = Arc::new(Preview {
        state: Mutex::new(State {
            site: Arc::new(site),
            revision: 1,
            error: None,
        }),
        changed: Condvar::new(),
        connections: AtomicUsize::new(0),
        event_streams: AtomicUsize::new(0),
    });
    start_watcher(root, initial, Arc::clone(&preview))?;
    accept_connections(&mut listener.incoming(), &preview, &mut |stream, slot| {
        spawn("preview-http", move || {
            let _ = http::serve(stream, &slot.0);
            drop(slot);
        })
    })
}

fn start_watcher(root: std::path::PathBuf, initial: u64, worker: Arc<Preview>) -> Result<()> {
    spawn("preview-build", move || {
        let mut watcher = Watcher {
            observed: Ok(initial),
            pending: false,
        };
        loop {
            thread::sleep(WATCH_INTERVAL);
            if watcher.settled(stamp(&root)) {
                let next = watcher
                    .observed
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|_| validate_site(&root))
                    .and_then(Snapshot::freeze);
                watcher.complete(&worker, stamp(&root), next);
            }
        }
    })
}

#[cfg(test)]
#[path = "tests/preview.rs"]
mod tests;
