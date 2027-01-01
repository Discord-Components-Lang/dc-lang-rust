<div align="center">
  <p><a href="README.ru.md">Русский</a> · <strong>English</strong></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="../../.github/logo-light.svg">
    <img alt="DC Lang" src="../../.github/logo-light.svg" width="420">
  </picture>
  <p>Load and reload .dc files across Tokio tasks.</p>
</div>

<div align="center">

[![release-v0.3.0](https://img.shields.io/badge/release-v0.3.0-5865f2)](https://github.com/Discord-Components-Lang/dc-lang-rust/releases/tag/v0.3.0) [![Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-286a92)](../../LICENSE)

<a href="#dc-lang-runtime">dc-lang-runtime</a> · <a href="#reloading">Reloading</a>
</div>

---

## dc-lang-runtime

In an empty directory with Rust 2024 support, run

```sh
cargo init --bin --name hello_dc
cargo add dc-lang-runtime@0.3.0
cargo add tokio@1 --features macros,rt-multi-thread
mkdir components
```

Save this as `components/card.dc`.

```dc
message Hello(name: String) { text("Hi $name") }
```

Replace `src/main.rs` and run `cargo run`. Expect `Hi Ada`.

```rust,no_run
#[tokio::main]
async fn main() -> dc_lang_runtime::Result<()> {
    let engine = dc_lang_runtime::builder().directory("components").build().await?;
    let json = engine.render("card/Hello", ("Ada",)).await?;
    assert_eq!(json["components"][0]["content"], "Hi Ada");
    println!("{}", json["components"][0]["content"].as_str().unwrap());
    Ok(())
}
```

## Reloading

Tasks share immutable snapshots. The default `watch` feature polls for changes. Disable default features for manual reloads.

[Rust SDK](../../README.md)
