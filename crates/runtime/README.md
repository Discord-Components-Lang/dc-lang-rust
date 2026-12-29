# dc-lang-runtime

Load DC Lang files through Tokio. Each engine shares immutable snapshots across tasks.
The default watch feature enables background polling. Disable it for manual reloads.

```rust,no_run
# async fn example() -> dc_lang_runtime::Result<()> {
let engine = dc_lang_runtime::builder().directory("components").build().await?;
let value = engine.render("profile/Profile", ("Ada",)).await?;
# Ok(())
# }
```
