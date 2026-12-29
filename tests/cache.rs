use dcl::*;
use std::path::PathBuf;
#[cfg(feature = "watch")]
use std::time::Duration;
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "dcl-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, data: &str) {
        std::fs::write(self.0.join("a.dc"), data).unwrap();
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
const SOURCE: &str = r#"message Hello(name:String) { text("Hi $name") }"#;
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn race() -> Result<()> {
    let dir = Temp::new("race");
    dir.write(SOURCE);
    let e = builder().directory(&dir.0).watch(false).build().await?;
    assert!(e.render("a/Hello", ()).await.is_err());
    assert_eq!(e.cache_stats().files, 0);
    let mut tasks = tokio::task::JoinSet::new();
    for i in 0..100 {
        let e = e.clone();
        tasks.spawn(async move {
            let v = e.render("a/Hello", (i.to_string(),)).await.unwrap();
            assert_eq!(v["components"][0]["content"], format!("Hi {i}"));
        });
    }
    while let Some(t) = tasks.join_next().await {
        t.unwrap()
    }
    assert_eq!(e.cache_stats().hits, 99);
    assert_eq!(e.cache_stats().misses, 2);
    dir.write("message Hello { text(unknown) }");
    assert!(e.reload("a").await.is_err());
    assert_eq!(
        e.render("a/Hello", ("A",)).await?["components"][0]["content"],
        "Hi A"
    );
    dir.write("message Hello { text(\"new\") }");
    e.reload_all().await?;
    assert_eq!(
        e.render("a/Hello", ()).await?["components"][0]["content"],
        "new"
    );
    std::fs::remove_file(dir.0.join("a.dc"))?;
    assert!(e.render("a/Hello", ()).await.is_ok());
    e.invalidate("a")?;
    assert!(e.render("a/Hello", ()).await.is_err());
    Ok(())
}
#[cfg(feature = "watch")]
#[tokio::test]
async fn reload() -> Result<()> {
    let dir = Temp::new("reload");
    dir.write(SOURCE);
    let e = builder()
        .directory(&dir.0)
        .watch(true)
        .interval(Duration::from_millis(15))
        .preload(true)
        .build()
        .await?;
    dir.write("message Hello { text(");
    tokio::time::timeout(Duration::from_secs(5), async {
        while e.last_error("a").await.unwrap().is_none() {
            tokio::time::sleep(Duration::from_millis(15)).await
        }
    })
    .await
    .unwrap();
    assert_eq!(
        e.render("a/Hello", ("A",)).await?["components"][0]["content"],
        "Hi A"
    );
    dir.write(&SOURCE.replace("Hi", "Yo"));
    tokio::time::timeout(Duration::from_secs(5), async {
        while e.last_error("a").await.unwrap().is_some() {
            tokio::time::sleep(Duration::from_millis(15)).await
        }
    })
    .await
    .unwrap();
    assert_eq!(
        e.render("a/Hello", ("A",)).await?["components"][0]["content"],
        "Yo A"
    );
    Ok(())
}
#[cfg(unix)]
#[tokio::test]
async fn outside() -> Result<()> {
    let root = Temp::new("root");
    let outside = Temp::new("outside");
    outside.write(SOURCE);
    std::os::unix::fs::symlink(outside.0.join("a.dc"), root.0.join("a.dc"))?;
    let e = Engine::new(&root.0).await?;
    assert!(e.render("a/Hello", ("A",)).await.is_err());
    Ok(())
}
#[tokio::test]
async fn snapshots() -> Result<()> {
    let dir = Temp::new("pins");
    dir.write(SOURCE);
    let engine = builder().directory(&dir.0).watch(false).build().await?;
    let old = engine.template("a/Hello").await?;
    dir.write("message Hello { text(\"\") }");
    assert!(engine.reload("a").await.is_err());
    dir.write("message Hello { text(\"new\") }");
    engine.reload("a").await?;
    assert_eq!(
        engine.render("a/Hello", ()).await?["components"][0]["content"],
        "new"
    );
    assert_eq!(old.render(("A",))?["components"][0]["content"], "Hi A");
    Ok(())
}

#[cfg(not(feature = "watch"))]
#[tokio::test]
async fn explicit_watch_requires_feature() {
    let dir = Temp::new("disabled");
    let result = builder().directory(&dir.0).watch(true).build().await;
    assert!(matches!(result, Err(Error(message)) if message.contains("watch")));
}
