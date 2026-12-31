use dcl::{Value, compile_project};
use std::{collections::HashMap, fs};
const MAIN: &str = r#"import { BRAND, Player } from "./data.dc"
import { Greeting } from "lib/view.dc"
const PREFIX = "caller"
message Welcome(player: Player) { text(BRAND) Greeting(player) }"#;
const VIEW: &str = r#"import { Player } from "../data.dc"
const PREFIX = "private"
component Line(p:Player) { text("$PREFIX: ${p.name}") }
component Greeting(p: Player) { Line(p) }
message Hidden { text("secret") }"#;
const DATA: &str = r#"const BRAND = "DC" struct Player { name: String }"#;
#[test]
fn lexical_diamond() {
    let mut files: HashMap<String, String> =
        [("main.dc", MAIN), ("lib/view.dc", VIEW), ("data.dc", DATA)]
            .map(|(k, v)| (k.into(), v.into()))
            .into();
    let p = compile_project("main.dc", &files).unwrap();
    let args: Value = serde_json::json!({"player":{"name":"Lin"}});
    let r = p.render("Welcome", args).unwrap();
    assert_eq!(r["components"][1]["content"], "private: Lin");
    assert_eq!(p.names().count(), 1);
    files.insert("data.dc".into(), "const BRAND = @".into());
    let d = compile_project("main.dc", &files).unwrap_err();
    let cause = d.cause.unwrap();
    assert_eq!(cause.file.as_deref(), Some("data.dc"));
    assert_eq!(cause.start.byte, 14);
    files.insert("data.dc".into(), DATA.into());
    for (src, error) in [
        ("import { Player } from \"lib/view.dc\"", "re-exported"),
        ("import { Hidden } from \"lib/view.dc\"", "cannot import"),
        ("import { Player, Player } from \"data.dc\"", "duplicate"),
        (
            "import { Player } from \"data.dc\" struct Player {}",
            "conflicts",
        ),
        ("import { Player } from \"../data.dc\"", "outside"),
        ("import { X } from \"main.dc\"", "cycle"),
        ("import { X } from \"absent.dc\"", "missing"),
        (
            "import { Greeting } from \"lib/view.dc\" message M { Line() }",
            "unknown",
        ),
    ] {
        files.insert("main.dc".into(), src.into());
        let d = compile_project("main.dc", &files).unwrap_err();
        assert!(d.message.contains(error), "{d}");
    }
}
#[tokio::test]
async fn reload_graph() {
    let root = std::env::temp_dir().join(format!("dc-modules-{}", std::process::id()));
    fs::create_dir_all(root.join("lib")).unwrap();
    fs::write(
        root.join("main.dc"),
        r#"import { Row } from "lib/view.dc" message M { Row() }"#,
    )
    .unwrap();
    fs::write(
        root.join("lib/view.dc"),
        r#"import { BRAND } from "../data.dc" component Row { text(BRAND) }"#,
    )
    .unwrap();
    let path = root.join("data.dc");
    fs::write(&path, DATA).unwrap();
    let e = dcl::builder()
        .directory(&root)
        .watch(false)
        .build()
        .await
        .unwrap();
    let first = e.render("main/M", ()).await.unwrap();
    fs::rename(&path, root.join("moved.dc")).unwrap();
    assert!(e.reload("data").await.is_err());
    assert_eq!(first, e.render("main/M", ()).await.unwrap());
    fs::write(&path, DATA.replace("DC", "new")).unwrap();
    e.reload("data").await.unwrap();
    assert_eq!(
        e.render("main/M", ()).await.unwrap()["components"][0]["content"],
        "new"
    );
    assert!(e.last_error("main").await.unwrap().is_none());
    e.invalidate("data").unwrap();
    assert_eq!(e.cache_stats().files, 0);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("moved.dc"), root.join("lib/escape.dc")).unwrap();
        assert!(dcl::compile_file(&root.join("lib"), "escape.dc").is_err());
    }
    fs::remove_dir_all(root).unwrap();
}
