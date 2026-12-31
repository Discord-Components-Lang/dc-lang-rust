//! Per-file writers publish immutable snapshots. No map lock spans an await.
use super::*;
use std::{
    path::{Component, Path, PathBuf},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::sync::Mutex;

/// Root used to resolve relative component directories.
#[derive(Default, Debug, Clone)]
pub enum BaseDir {
    /// Current process directory at initialization.
    #[default]
    WorkingDirectory,
    /// Parent of the running executable.
    Executable,
    /// Explicit base for relative paths.
    Custom(PathBuf),
}
/// Engine configuration. The default directory is `components`.
pub struct Builder {
    root: PathBuf,
    base: BaseDir,
    watch: bool,
    interval: Duration,
    preload: bool,
}
/// Start a configuration for either a private or global engine.
pub fn builder() -> Builder {
    Builder {
        root: "components".into(),
        base: BaseDir::default(),
        watch: cfg!(feature = "watch"),
        interval: Duration::from_millis(500),
        preload: false,
    }
}
impl Builder {
    /// Select a template directory. Absolute paths keep their OS meaning.
    pub fn directory(mut self, path: impl Into<PathBuf>) -> Self {
        self.root = path.into();
        self
    }
    /// Resolve a relative directory against this base.
    pub fn relative_to(mut self, base: BaseDir) -> Self {
        self.base = base;
        self
    }
    /// Enable background change detection for cached files.
    pub fn watch(mut self, on: bool) -> Self {
        self.watch = on;
        self
    }
    /// Time between background scans. Minimum 10 ms.
    pub fn interval(mut self, d: Duration) -> Self {
        self.interval = d.max(Duration::from_millis(10));
        self
    }
    /// Compile all .dc files before returning.
    pub fn preload(mut self, on: bool) -> Self {
        self.preload = on;
        self
    }
    /// Construct a private engine inside a Tokio runtime.
    pub async fn build(self) -> Result<Engine> {
        let base = match self.base {
            BaseDir::WorkingDirectory => std::env::current_dir()?,
            BaseDir::Executable => std::env::current_exe()?
                .parent()
                .ok_or_else(|| Error("executable has no parent".into()))?
                .to_owned(),
            BaseDir::Custom(p) => p,
        };
        let root = tokio::fs::canonicalize(base.join(self.root)).await?;
        require(
            tokio::fs::metadata(&root).await?.is_dir(),
            "expected directory",
        )?;
        let e = Engine(Arc::new(Inner {
            root,
            files: Default::default(),
            hits: Default::default(),
            misses: Default::default(),
            reloads: Default::default(),
            failures: Default::default(),
        }));
        if self.preload {
            e.preload().await?;
        }
        if self.watch {
            #[cfg(not(feature = "watch"))]
            return fail("enable feature watch");
            #[cfg(feature = "watch")]
            {
                let weak = Arc::downgrade(&e.0);
                tokio::spawn(async move {
                    loop {
                        tokio::time::sleep(self.interval).await;
                        let Some(inner) = weak.upgrade() else { break };
                        let e = Engine(inner);
                        for (name, slot) in e.slots() {
                            if slot.get().is_some() {
                                let path = e.0.root.join(format!("{name}.dc"));
                                if matches!(tokio::fs::try_exists(path).await, Ok(false)) {
                                    // Allow one scan for an editor's temporary rename.
                                    let mut rev = slot.writer.lock().await;
                                    if rev.missing {
                                        *slot.snapshot.write().unwrap() = None;
                                        rev.source = None;
                                    }
                                    rev.missing = true;
                                } else {
                                    let _ = e.refresh(&name, &slot, false).await;
                                }
                            }
                        }
                    }
                });
            }
        }
        Ok(e)
    }
    /// Install the global engine once.
    pub async fn init(self) -> Result<()> {
        GLOBAL
            .set(self.build().await?)
            .map_err(|_| Error("dcl already initialized".into()))
    }
}
static GLOBAL: OnceLock<Engine> = OnceLock::new();
/// Initialize global payload functions. For independent roots use [Engine].
pub async fn init(path: impl Into<PathBuf>) -> Result<()> {
    builder().directory(path).init().await
}
/// Access the initialized global engine.
pub fn engine() -> Result<&'static Engine> {
    GLOBAL
        .get()
        .ok_or_else(|| Error("call dcl::init first".into()))
}
/// Cheap, thread-safe handle sharing the same cache and watcher.
#[derive(Clone)]
pub struct Engine(Arc<Inner>);
struct Inner {
    root: PathBuf,
    files: RwLock<HashMap<String, Arc<Slot>>>,
    hits: AtomicU64,
    misses: AtomicU64,
    reloads: AtomicU64,
    failures: AtomicU64,
}
#[derive(Default)]
struct Slot {
    snapshot: RwLock<Option<Arc<Program>>>,
    writer: Mutex<Revision>,
}
#[derive(Default)]
struct Revision {
    missing: bool,
    source: Option<Arc<Sources>>,
    error: Option<Error>,
}
impl Slot {
    fn get(&self) -> Option<Arc<Program>> {
        self.snapshot.read().unwrap().clone()
    }
}
/// Cache snapshot. Counters are cumulative over the engine lifetime.
#[derive(Debug, Default, Clone, Copy)]

pub struct CacheStats {
    /// Published files.
    pub files: usize,
    /// Declarations available for rendering.
    pub templates: usize,
    /// Renders served by a published snapshot.
    pub hits: u64,
    /// Cold load attempts, including failed renders.
    pub misses: u64,
    /// Successful explicit or automatic refreshes, including preload.
    pub reloads: u64,
    /// Distinct consecutive refresh failures.
    pub failed_reloads: u64,
}
fn key(name: &str) -> Result<&str> {
    let name = name.strip_suffix(".dc").unwrap_or(name);
    require(
        !name.contains(['\\', ':'])
            && name
                .split('/')
                .all(|s| !s.is_empty() && s != "." && s != "..")
            && Path::new(name)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "invalid relative template path",
    )?;
    Ok(name)
}
impl Engine {
    /// Construct an engine with the default watcher policy.
    pub async fn new(root: impl Into<PathBuf>) -> Result<Self> {
        builder().directory(root).build().await
    }
    fn slots(&self) -> Vec<(String, Arc<Slot>)> {
        self.0
            .files
            .read()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
    fn slot(&self, k: &str) -> Arc<Slot> {
        if let Some(s) = self.0.files.read().unwrap().get(k) {
            return s.clone();
        }
        self.0
            .files
            .write()
            .unwrap()
            .entry(k.into())
            .or_default()
            .clone()
    }
    async fn parse(
        &self,
        k: &str,
        previous: Option<Arc<Sources>>,
    ) -> Result<Option<(Arc<Sources>, Program)>> {
        let root = self.0.root.clone();
        let entry = format!("{k}.dc");
        tokio::task::spawn_blocking(move || {
            if previous.is_some_and(|s| s.unchanged(&root)) {
                return Ok(None);
            }
            let (sources, p) = Sources::load(&root, &entry).map_err(|d| Error(d.to_string()))?;
            Ok(Some((Arc::new(sources), p)))
        })
        .await
        .map_err(|e| Error(e.to_string()))?
    }
    /// Render by file and declaration, e.g. `admin/profile/Profile`.
    pub async fn render(&self, path: &str, args: impl Serialize) -> Result<Value> {
        self.payload(path, serde_json::to_value(args)?, Kind::Render)
            .await
    }
    pub(crate) async fn payload(&self, path: &str, args: Value, kind: Kind) -> Result<Value> {
        let (file, name) = path
            .rsplit_once('/')
            .ok_or_else(|| Error("expected file/Template".into()))?;
        let k = key(file)?;
        let slot = self.slot(k);
        let run = |p: &Program| {
            kind.apply(p, name, args)
                .map_err(|e| Error(format!("{path}: {e}")))
        };
        if let Some(p) = slot.get() {
            self.0.hits.fetch_add(1, Relaxed);
            return run(&p);
        }
        let mut rev = slot.writer.lock().await;
        if let Some(p) = slot.get() {
            self.0.hits.fetch_add(1, Relaxed);
            return run(&p);
        }
        self.0.misses.fetch_add(1, Relaxed);
        let (source, p) = self.parse(k, None).await?.unwrap();
        let result = run(&p)?;
        *rev = Revision {
            missing: false,
            source: Some(source),
            error: None,
        };
        *slot.snapshot.write().unwrap() = Some(Arc::new(p));
        Ok(result)
    }
    async fn refresh(&self, k: &str, slot: &Slot, force: bool) -> Result<()> {
        let mut rev = slot.writer.lock().await;
        rev.missing = false;
        let result: Result<()> = async {
            let previous = if force || rev.error.is_some() {
                None
            } else {
                rev.source.clone()
            };
            let Some((source, p)) = self.parse(k, previous).await? else {
                return Ok(());
            };
            rev.source = Some(source);
            p.validate_defaults()?;
            *slot.snapshot.write().unwrap() = Some(Arc::new(p));
            rev.error = None;
            self.0.reloads.fetch_add(1, Relaxed);
            Ok(())
        }
        .await;
        result.map_err(|e| {
            let e = Error(format!("{k}.dc:{e}"));
            if rev.error.as_ref().map(|e| &e.0) != Some(&e.0) {
                self.0.failures.fetch_add(1, Relaxed);
            }
            rev.error = Some(e.clone());
            e
        })
    }
    /// Last reload failure, cleared by a successful reload.
    pub async fn last_error(&self, file: &str) -> Result<Option<Error>> {
        Ok(self.slot(key(file)?).writer.lock().await.error.clone())
    }
    /// Refresh the file and all cached dependents. Preserve good snapshots on failure.
    pub async fn reload(&self, file: &str) -> Result<()> {
        let k = key(file)?;
        let mut result = self.refresh(k, &self.slot(k), true).await;
        let path = format!("{k}.dc");
        for (name, slot) in self.slots() {
            if slot.get().is_some_and(|p| p.depends_on(&path)) {
                result = result.and(self.refresh(&name, &slot, true).await);
            }
        }
        result
    }
    /// Reload all cached files, returning the first error after processing them.
    pub async fn reload_all(&self) -> Result<()> {
        let mut r = Ok(());
        for (k, s) in self.slots() {
            if s.get().is_some() {
                r = r.and(self.refresh(&k, &s, true).await)
            }
        }
        r
    }
    /// Recursively compile .dc files, skipping symlinks.
    pub async fn preload(&self) -> Result<()> {
        let mut dirs = vec![self.0.root.clone()];
        while let Some(dir) = dirs.pop() {
            let mut stream = tokio::fs::read_dir(dir).await?;
            while let Some(f) = stream.next_entry().await? {
                let t = f.file_type().await?;
                let p = f.path();
                if t.is_dir() {
                    dirs.push(p)
                } else if t.is_file() && p.extension().is_some_and(|x| x == "dc") {
                    self.reload(
                        &p.strip_prefix(&self.0.root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    )
                    .await?;
                }
            }
        }
        Ok(())
    }
    /// Drop a file and its cached dependents, leaving ongoing readers alone.
    pub fn invalidate(&self, file: &str) -> Result<()> {
        let k = key(file)?;
        let path = format!("{k}.dc");
        self.0
            .files
            .write()
            .unwrap()
            .retain(|name, slot| name != k && !slot.get().is_some_and(|p| p.depends_on(&path)));
        Ok(())
    }
    /// Forget all loaded programs.
    pub fn clear_cache(&self) {
        self.0.files.write().unwrap().clear()
    }
    /// Return cache counters without reading files.
    pub fn cache_stats(&self) -> CacheStats {
        let mut stats = CacheStats {
            hits: self.0.hits.load(Relaxed),
            misses: self.0.misses.load(Relaxed),
            reloads: self.0.reloads.load(Relaxed),
            failed_reloads: self.0.failures.load(Relaxed),
            ..Default::default()
        };
        for (_, s) in self.slots() {
            if let Some(p) = s.get() {
                stats.files += 1;
                stats.templates += p.names().count()
            }
        }
        stats
    }
}

/// Snapshot of one declaration. Reloading the engine does not mutate this handle.
#[derive(Clone)]
pub struct CompiledTemplate {
    program: Arc<Program>,
    name: String,
}
impl CompiledTemplate {
    /// Evaluate this declaration synchronously without accessing the engine.
    pub fn render(&self, args: impl Serialize) -> Result<Value> {
        self.program.render(&self.name, args)
    }
}
impl Engine {
    /// Compile on demand and pin a version for repeated synchronous renders.
    pub async fn template(&self, path: &str) -> Result<CompiledTemplate> {
        let (file, name) = path
            .rsplit_once('/')
            .ok_or_else(|| Error("expected file/Template".into()))?;
        let file = key(file)?;
        let slot = self.slot(file);
        if slot.get().is_none() {
            self.refresh(file, &slot, false).await?;
        }
        let program = slot
            .get()
            .ok_or_else(|| Error("template unavailable".into()))?;
        require(
            program.names().any(|n| n == name),
            format!("unknown template {name}"),
        )?;
        Ok(CompiledTemplate {
            program,
            name: name.into(),
        })
    }
}
/// Preload all files using the global engine.
pub async fn preload() -> Result<()> {
    engine()?.preload().await
}
/// Force a global reload of one file.
pub async fn reload(file: &str) -> Result<()> {
    engine()?.reload(file).await
}
/// Reload the global cache.
pub async fn reload_all() -> Result<()> {
    engine()?.reload_all().await
}
/// Remove a file from the global cache.
pub fn invalidate(file: &str) -> Result<()> {
    engine()?.invalidate(file)
}
/// Clear the global cache.
pub fn clear_cache() -> Result<()> {
    engine()?.clear_cache();
    Ok(())
}
/// Inspect global cache counters.
pub fn cache_stats() -> Result<CacheStats> {
    Ok(engine()?.cache_stats())
}
