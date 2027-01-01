//! Files. Under [`GAME`]: the game's, listed by a manifest the page loads first ([`set_manifest`]) and read over HTTP;
//! read-only. Everything else lives in memory ([`put`] fills it at the start, [`take_changed`] tells the page what to
//! keep).

use crate::sync::{Arc, Mutex, OnceLock, RwLock};
use crate::time::SystemTime;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
pub use std::fs::TryLockError;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Where the game's files appear.
pub const GAME: &str = "/game";

struct Manifest {
    /// The address the paths are under.
    base: String,
    /// Lower-case path below GAME: its path as served, and its size.
    files: HashMap<String, (String, u64)>,
    /// Lower-case folder: what is in it, as served, and whether it is a folder.
    dirs: HashMap<String, BTreeSet<(String, bool)>>,
}

static MANIFEST: OnceLock<Manifest> = OnceLock::new();

/// `list`: a line "size path" for each file.
pub fn set_manifest(base: &str, list: &str) {
    let mut m = Manifest { base: base.trim_end_matches('/').into(), files: HashMap::new(), dirs: HashMap::new() };
    for l in list.lines() {
        let Some((size, path)) = l.split_once(' ') else { continue };
        let Ok(size) = size.parse() else { continue };
        m.files.insert(path.to_lowercase(), (path.into(), size));
        let (mut at, mut folder) = (path, false);
        while !at.is_empty() {
            let (dir, name) = at.rsplit_once('/').unwrap_or(("", at));
            if !m.dirs.entry(dir.to_lowercase()).or_default().insert((name.into(), folder)) {
                break;
            }
            (at, folder) = (dir, true);
        }
    }
    let _ = MANIFEST.set(m);
}

#[derive(Default)]
struct Mem {
    files: BTreeMap<PathBuf, (Arc<Vec<u8>>, SystemTimeOr)>,
    dirs: BTreeSet<PathBuf>,
    changed: BTreeSet<PathBuf>,
}

#[derive(Clone, Copy)]
struct SystemTimeOr(SystemTime);

static MEM: RwLock<Option<Mem>> = RwLock::new(None);

fn mem<R>(f: impl FnOnce(&mut Mem) -> R) -> R {
    f(MEM.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// A file kept from an earlier visit.
pub fn put(path: &str, bytes: Vec<u8>) {
    mem(|m| m.files.insert(clean(path.as_ref()), (Arc::new(bytes), SystemTimeOr(SystemTime::now()))));
}

/// The files written or removed since the last call; None for a removed one.
pub fn take_changed() -> Vec<(String, Option<Arc<Vec<u8>>>)> {
    mem(|m| {
        std::mem::take(&mut m.changed)
            .into_iter()
            .map(|p| (p.to_string_lossy().into_owned(), m.files.get(&p).map(|f| f.0.clone())))
            .collect()
    })
}

fn clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::from("/");
    for c in p.components() {
        match c {
            std::path::Component::Normal(n) => out.push(n),
            std::path::Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    out
}

fn missing(p: &Path) -> Error {
    Error::new(ErrorKind::NotFound, format!("{}: not found", p.display()))
}

/// The path below GAME, lower case; None outside it, and for the players' own files, which the game keeps in there: the
/// USER folder (macros, map markers, equipment sets, crafting history), kept like the settings.
fn game(p: &Path) -> Option<String> {
    let g = p.strip_prefix(GAME).ok()?.to_string_lossy().to_lowercase();
    (!own(&g)).then_some(g)
}

fn own(g: &str) -> bool {
    g.strip_prefix("final fantasy xi/").is_some_and(|r| r == "user" || r.starts_with("user/"))
}

fn read_only(p: &Path) -> Result<()> {
    match game(p) {
        Some(_) => Err(Error::new(ErrorKind::PermissionDenied, "the game's files are read-only here")),
        None => Ok(()),
    }
}

/// The last few game files read: the client opens some of them several times in a row.
static RECENT: Mutex<Vec<(String, Arc<Vec<u8>>)>> = Mutex::new(Vec::new());

fn bytes(path: &Path) -> Result<Arc<Vec<u8>>> {
    let p = clean(path);
    let Some(g) = game(&p) else {
        return mem(|m| m.files.get(&p).map(|f| f.0.clone())).ok_or_else(|| missing(&p));
    };
    let m = MANIFEST.get().ok_or_else(|| missing(&p))?;
    let (served, size) = m.files.get(&g).ok_or_else(|| missing(&p))?;
    let recent = || RECENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, b)) = recent().iter().find(|(n, _)| *n == g) {
        return Ok(b.clone());
    }
    let b = crate::js::read(&url(m, served))
        .filter(|b| b.len() as u64 == *size)
        .ok_or_else(|| Error::new(ErrorKind::ConnectionAborted, format!("{}: the download failed", p.display())))?;
    let b = Arc::new(b);
    if b.len() < 4 << 20 {
        let mut r = recent();
        if r.len() >= 16 {
            r.remove(0);
        }
        r.push((g, b.clone()));
    }
    Ok(b)
}

fn url(m: &Manifest, served: &str) -> String {
    format!("{}/{}", m.base, served.split('/').map(escape).collect::<Vec<_>>().join("/"))
}

/// Pieces of the game's big tables. The item files are up to 20 MB and a record is 3 KB of one: read whole, a list of
/// a hundred items stopped the game for minutes.
mod parts {
    use super::*;
    use crate::time::{Duration, Instant};

    /// 32 item records.
    const PIECE: u64 = 0x18000;
    /// Pieces kept (48 MB); the one not used for longest goes first.
    const KEPT: usize = 512;
    const LOADERS: usize = 4;
    /// A piece that failed is asked for again after this.
    const AGAIN: Duration = Duration::from_secs(5);

    type Key = (Arc<str>, u64);

    #[derive(Default)]
    struct Parts {
        have: HashMap<Key, (Arc<Vec<u8>>, u64)>,
        clock: u64,
        /// Asked for and not in yet, in that order; `coming` also has the ones being loaded.
        queue: std::collections::VecDeque<Key>,
        coming: std::collections::HashSet<Key>,
        failed: HashMap<Key, Instant>,
        loaders: usize,
    }

    static PARTS: Mutex<Option<Parts>> = Mutex::new(None);

    fn parts<R>(f: impl FnOnce(&mut Parts) -> R) -> R {
        f(PARTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
    }

    impl Parts {
        fn get(&mut self, k: &Key) -> Option<Arc<Vec<u8>>> {
            self.clock += 1;
            let e = self.have.get_mut(k)?;
            e.1 = self.clock;
            Some(e.0.clone())
        }

        fn put(&mut self, k: Key, b: Arc<Vec<u8>>) {
            if self.have.len() >= KEPT
                && let Some(old) = self.have.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone())
            {
                self.have.remove(&old);
            }
            self.clock += 1;
            self.failed.remove(&k);
            self.have.insert(k, (b, self.clock));
        }
    }

    fn load(k: &Key) -> Option<Arc<Vec<u8>>> {
        let m = MANIFEST.get()?;
        let (served, size) = m.files.get(&*k.0)?;
        let at = k.1 * PIECE;
        let len = PIECE.min(size.checked_sub(at)?);
        crate::js::read_part(&url(m, served), at, len).filter(|b| b.len() as u64 == len).map(Arc::new)
    }

    /// The pieces `len` bytes at `at` lie in.
    fn keys(p: &Path, at: u64, len: u64) -> Result<Vec<Key>> {
        let p = clean(p);
        let g: Arc<str> = game(&p).ok_or_else(|| missing(&p))?.into();
        let size = MANIFEST.get().and_then(|m| m.files.get(&*g)).ok_or_else(|| missing(&p))?.1;
        if len == 0 || at + len > size {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok((at / PIECE..=(at + len - 1) / PIECE).map(|n| (g.clone(), n)).collect())
    }

    /// `len` bytes at `at` of one of the game's files, waiting for what is not there yet.
    pub fn part(p: impl AsRef<Path>, at: u64, len: u64) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len as usize);
        for k in keys(p.as_ref(), at, len)? {
            let b = match parts(|p| p.get(&k)) {
                Some(b) => b,
                None => {
                    let b = load(&k).ok_or_else(|| Error::new(ErrorKind::ConnectionAborted, "the download failed"))?;
                    parts(|p| p.put(k.clone(), b.clone()));
                    b
                }
            };
            let start = k.1 * PIECE;
            let (from, to) = (at.max(start) - start, (at + len).min(start + PIECE) - start);
            out.extend_from_slice(b.get(from as usize..to as usize).ok_or(ErrorKind::UnexpectedEof)?);
        }
        Ok(out)
    }

    /// Whether [`part`] would answer at once. What is missing is loaded in the background.
    pub fn part_ready(p: impl AsRef<Path>, at: u64, len: u64) -> bool {
        // Not one of the game's files: `part` says so at once.
        let Ok(keys) = keys(p.as_ref(), at, len) else { return true };
        let (ready, start) = parts(|p| {
            let mut ready = true;
            for k in keys {
                if p.have.contains_key(&k) {
                    continue;
                }
                ready = false;
                if !p.coming.contains(&k) && p.failed.get(&k).is_none_or(|t| t.elapsed() > AGAIN) {
                    p.coming.insert(k.clone());
                    p.queue.push_back(k);
                }
            }
            let start = !p.queue.is_empty() && p.loaders < LOADERS;
            p.loaders += start as usize;
            (ready, start)
        });
        if start {
            crate::thread::spawn(loader);
        }
        ready
    }

    /// Loads what is asked for until nothing is.
    fn loader() {
        loop {
            let next = parts(|p| {
                let k = p.queue.pop_front();
                p.loaders -= k.is_none() as usize;
                k
            });
            let Some(k) = next else { return };
            let b = load(&k);
            parts(|p| {
                p.coming.remove(&k);
                match b {
                    Some(b) => p.put(k, b),
                    None => {
                        p.failed.insert(k, Instant::now());
                    }
                }
            });
        }
    }
}
pub use parts::{part, part_ready};

fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn store(p: PathBuf, b: Vec<u8>) {
    mem(|m| {
        m.changed.insert(p.clone());
        m.files.insert(p, (Arc::new(b), SystemTimeOr(SystemTime::now())));
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileType {
    dir: bool,
}

impl FileType {
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    pub fn is_file(&self) -> bool {
        !self.dir
    }
    pub fn is_symlink(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug)]
pub struct Permissions {
    readonly: bool,
}

impl Permissions {
    pub fn readonly(&self) -> bool {
        self.readonly
    }
    pub fn set_readonly(&mut self, r: bool) {
        self.readonly = r;
    }
}

#[derive(Clone, Debug)]
pub struct Metadata {
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

#[allow(clippy::len_without_is_empty)]
impl Metadata {
    pub fn len(&self) -> u64 {
        self.len
    }
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    pub fn is_file(&self) -> bool {
        !self.dir
    }
    pub fn is_symlink(&self) -> bool {
        false
    }
    pub fn file_type(&self) -> FileType {
        FileType { dir: self.dir }
    }
    pub fn modified(&self) -> Result<SystemTime> {
        self.modified.ok_or_else(|| ErrorKind::Unsupported.into())
    }
    pub fn created(&self) -> Result<SystemTime> {
        self.modified()
    }
    pub fn permissions(&self) -> Permissions {
        Permissions { readonly: self.modified.is_none() }
    }
}

pub fn metadata(p: impl AsRef<Path>) -> Result<Metadata> {
    let p = clean(p.as_ref());
    if let Some(g) = game(&p) {
        let m = MANIFEST.get().ok_or_else(|| missing(&p))?;
        return match m.files.get(&g) {
            Some((_, len)) => Ok(Metadata { dir: false, len: *len, modified: None }),
            None if m.dirs.contains_key(&g) => Ok(Metadata { dir: true, len: 0, modified: None }),
            None => Err(missing(&p)),
        };
    }
    mem(|m| match m.files.get(&p) {
        Some((b, t)) => Ok(Metadata { dir: false, len: b.len() as u64, modified: Some(t.0) }),
        None if is_dir(m, &p) => Ok(Metadata { dir: true, len: 0, modified: Some(SystemTime::now()) }),
        None => Err(missing(&p)),
    })
}

fn is_dir(m: &Mem, p: &Path) -> bool {
    m.dirs.contains(p) || m.files.keys().any(|f| f != p && f.starts_with(p))
}

pub fn symlink_metadata(p: impl AsRef<Path>) -> Result<Metadata> {
    metadata(p)
}

pub fn exists(p: impl AsRef<Path>) -> Result<bool> {
    Ok(metadata(p).is_ok())
}

pub fn canonicalize(p: impl AsRef<Path>) -> Result<PathBuf> {
    metadata(&p).map(|_| clean(p.as_ref()))
}

pub fn read(p: impl AsRef<Path>) -> Result<Vec<u8>> {
    bytes(p.as_ref()).map(|b| Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}

pub fn read_to_string(p: impl AsRef<Path>) -> Result<String> {
    String::from_utf8(read(p)?).map_err(|e| Error::new(ErrorKind::InvalidData, e))
}

pub fn write(p: impl AsRef<Path>, b: impl AsRef<[u8]>) -> Result<()> {
    let p = clean(p.as_ref());
    read_only(&p)?;
    store(p, b.as_ref().to_vec());
    Ok(())
}

pub fn create_dir_all(p: impl AsRef<Path>) -> Result<()> {
    let p = clean(p.as_ref());
    read_only(&p)?;
    mem(|m| m.dirs.extend(p.ancestors().map(Path::to_path_buf)));
    Ok(())
}

pub fn create_dir(p: impl AsRef<Path>) -> Result<()> {
    create_dir_all(p)
}

pub fn remove_file(p: impl AsRef<Path>) -> Result<()> {
    let p = clean(p.as_ref());
    read_only(&p)?;
    mem(|m| {
        m.files.remove(&p).ok_or_else(|| missing(&p))?;
        m.changed.insert(p);
        Ok(())
    })
}

pub fn remove_dir(p: impl AsRef<Path>) -> Result<()> {
    remove_dir_all(p)
}

pub fn remove_dir_all(p: impl AsRef<Path>) -> Result<()> {
    let p = clean(p.as_ref());
    read_only(&p)?;
    mem(|m| {
        let gone: Vec<PathBuf> = m.files.keys().filter(|f| f.starts_with(&p)).cloned().collect();
        for f in gone {
            m.files.remove(&f);
            m.changed.insert(f);
        }
        m.dirs.retain(|d| !d.starts_with(&p));
    });
    Ok(())
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    let (from, to) = (clean(from.as_ref()), clean(to.as_ref()));
    read_only(&from)?;
    read_only(&to)?;
    mem(|m| {
        let moved: Vec<PathBuf> = m.files.keys().filter(|f| f.starts_with(&from)).cloned().collect();
        if moved.is_empty() && !m.dirs.contains(&from) {
            return Err(missing(&from));
        }
        for f in moved {
            let new = match f.strip_prefix(&from) {
                Ok(r) if !r.as_os_str().is_empty() => to.join(r),
                _ => to.clone(),
            };
            let b = m.files.remove(&f).unwrap();
            m.files.insert(new.clone(), b);
            m.changed.extend([f, new]);
        }
        if m.dirs.remove(&from) {
            m.dirs.insert(to);
        }
        Ok(())
    })
}

pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<u64> {
    let b = read(from)?;
    write(to, &b)?;
    Ok(b.len() as u64)
}

pub fn set_permissions(_: impl AsRef<Path>, _: Permissions) -> Result<()> {
    Ok(())
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    path: PathBuf,
    dir: bool,
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }
    pub fn file_name(&self) -> OsString {
        self.path.file_name().unwrap_or_default().to_owned()
    }
    pub fn file_type(&self) -> Result<FileType> {
        Ok(FileType { dir: self.dir })
    }
    pub fn metadata(&self) -> Result<Metadata> {
        metadata(&self.path)
    }
}

#[derive(Debug)]
pub struct ReadDir(std::vec::IntoIter<DirEntry>);

impl Iterator for ReadDir {
    type Item = Result<DirEntry>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(Ok)
    }
}

pub fn read_dir(p: impl AsRef<Path>) -> Result<ReadDir> {
    let p = clean(p.as_ref());
    if let Some(g) = game(&p) {
        let d = MANIFEST.get().and_then(|m| m.dirs.get(&g)).ok_or_else(|| missing(&p))?;
        let v: Vec<_> = d.iter().map(|(n, dir)| DirEntry { path: p.join(n), dir: *dir }).collect();
        return Ok(ReadDir(v.into_iter()));
    }
    mem(|m| {
        if !is_dir(m, &p) {
            return Err(missing(&p));
        }
        let mut out: BTreeMap<PathBuf, bool> = BTreeMap::new();
        for f in m.files.keys() {
            if let Some(n) = f.strip_prefix(&p).ok().and_then(|r| r.components().next()) {
                let at = p.join(n);
                out.insert(at.clone(), at != *f);
            }
        }
        for d in m.dirs.iter().filter(|d| d.parent() == Some(&p)) {
            out.insert(d.clone(), true);
        }
        Ok(ReadDir(out.into_iter().map(|(path, dir)| DirEntry { path, dir }).collect::<Vec<_>>().into_iter()))
    })
}

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

macro_rules! option {
    ($($n:ident)*) => { $(pub fn $n(&mut self, on: bool) -> &mut Self { self.$n = on; self })* };
}

impl OpenOptions {
    pub fn new() -> Self {
        Self::default()
    }
    option!(read write append truncate create create_new);

    pub fn open(&self, p: impl AsRef<Path>) -> Result<File> {
        let p = clean(p.as_ref());
        let writes = self.write || self.append;
        if writes {
            read_only(&p)?;
        }
        let there = bytes(&p);
        let data = match there {
            Ok(_) if self.create_new => return Err(ErrorKind::AlreadyExists.into()),
            Ok(_) if self.truncate => Default::default(),
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound && writes && (self.create || self.create_new) => {
                Default::default()
            }
            Err(e) => return Err(e),
        };
        if writes {
            store(p.clone(), data.to_vec());
        }
        let (path, append) = (writes.then_some(p), self.append);
        Ok(File { path, append, open: Mutex::new(Open { data, at: 0, dirty: false }) })
    }
}

#[derive(Debug)]
struct Open {
    data: Arc<Vec<u8>>,
    at: u64,
    dirty: bool,
}

/// A file's bytes, taken when it is opened; a written one goes back to the store when it is flushed or dropped.
#[derive(Debug)]
pub struct File {
    path: Option<PathBuf>,
    append: bool,
    open: Mutex<Open>,
}

impl File {
    pub fn open(p: impl AsRef<Path>) -> Result<Self> {
        OpenOptions::new().read(true).open(p)
    }
    pub fn create(p: impl AsRef<Path>) -> Result<Self> {
        OpenOptions::new().write(true).create(true).truncate(true).open(p)
    }
    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }
    fn with<R>(&self, f: impl FnOnce(&mut Open) -> R) -> R {
        f(&mut self.open.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn save(&self) {
        let Some(p) = &self.path else { return };
        if let Some(d) = self.with(|o| std::mem::take(&mut o.dirty).then(|| o.data.to_vec())) {
            store(p.clone(), d);
        }
    }
    /// The same bytes, on their own from here.
    pub fn try_clone(&self) -> Result<Self> {
        let open = self.with(|o| Open { data: o.data.clone(), at: o.at, dirty: false });
        Ok(Self { path: self.path.clone(), append: self.append, open: Mutex::new(open) })
    }
    pub fn sync_all(&self) -> Result<()> {
        self.save();
        Ok(())
    }
    pub fn sync_data(&self) -> Result<()> {
        self.sync_all()
    }
    pub fn set_len(&self, n: u64) -> Result<()> {
        self.with(|o| {
            Arc::make_mut(&mut o.data).resize(n as usize, 0);
            o.dirty = true;
        });
        Ok(())
    }
    pub fn metadata(&self) -> Result<Metadata> {
        let len = self.with(|o| o.data.len() as u64);
        Ok(Metadata { dir: false, len, modified: self.path.is_some().then(SystemTime::now) })
    }
    pub fn try_lock(&self) -> std::result::Result<(), TryLockError> {
        Ok(())
    }
    pub fn lock(&self) -> Result<()> {
        Ok(())
    }
    pub fn unlock(&self) -> Result<()> {
        Ok(())
    }
    pub fn set_modified(&self, _: SystemTime) -> Result<()> {
        Ok(())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        self.save()
    }
}

impl Read for &File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.with(|o| {
            let from = (o.at as usize).min(o.data.len());
            let n = buf.len().min(o.data.len() - from);
            buf[..n].copy_from_slice(&o.data[from..from + n]);
            o.at += n as u64;
            Ok(n)
        })
    }
}

impl Write for &File {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        if self.path.is_none() {
            return Err(ErrorKind::PermissionDenied.into());
        }
        self.with(|o| {
            let d = Arc::make_mut(&mut o.data);
            let at = if self.append { d.len() } else { o.at as usize };
            if d.len() < at + b.len() {
                d.resize(at + b.len(), 0);
            }
            d[at..at + b.len()].copy_from_slice(b);
            o.at = (at + b.len()) as u64;
            o.dirty = true;
            Ok(b.len())
        })
    }
    fn flush(&mut self) -> Result<()> {
        self.save();
        Ok(())
    }
}

impl Seek for &File {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        self.with(|o| {
            let at = match to {
                SeekFrom::Start(n) => Some(n),
                SeekFrom::End(n) => (o.data.len() as u64).checked_add_signed(n),
                SeekFrom::Current(n) => o.at.checked_add_signed(n),
            };
            o.at = at.ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
            Ok(o.at)
        })
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (&*self).read(buf)
    }
}

impl Write for File {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        (&*self).write(b)
    }
    fn flush(&mut self) -> Result<()> {
        (&*self).flush()
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        (&*self).seek(to)
    }
}
