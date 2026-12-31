#[path = "shared/compare.rs"]
mod compare;
use compare::normalized;
use serde_json::{Value, json};
use std::{fs, path::Path};

#[tokio::test]
async fn compatibility() -> dcl::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/shared");
    let engine = dcl::builder()
        .directory(root.join("templates"))
        .watch(false)
        .preload(true)
        .build()
        .await?;
    let mut count = 0;
    for entry in fs::read_dir(root.join("templates"))? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "dc") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap();
        let load = |folder: &str| -> dcl::Result<Value> {
            Ok(serde_json::from_slice(&fs::read(
                root.join(folder).join(format!("{name}.json")),
            )?)?)
        };
        let input = load("input")?;
        let expected = normalized(load("expected")?);
        let program = dc_lang_core::compile_file(&root.join("templates"), &format!("{name}.dc"))
            .map_err(|d| dcl::Error(d.to_string()))?;
        let value = program.render(name, &input)?;
        assert_eq!(normalized(value.clone()), expected, "{name}");
        assert_eq!(
            engine.render(&format!("{name}/{name}"), input).await?,
            value
        );
        count += 1;
    }
    assert!(count > 0);
    Ok(())
}

#[test]
fn keep_user_data() {
    let data = json!({"custom_id":"keep","emoji":{"id":"99"},"default_values":[{"type":"user","id":"123"}]});
    assert_eq!(normalized(data.clone()), data);
}

#[test]
#[should_panic(expected = "duplicate component ID")]
fn reject_duplicate_ids() {
    normalized(json!([{"type":10,"id":2},{"type":1,"id":2}]));
}
