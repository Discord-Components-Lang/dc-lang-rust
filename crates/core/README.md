<div align="center">
  <p><a href="README.ru.md">Русский</a> · <strong>English</strong></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="../../.github/logo-light.svg">
    <img alt="DC Lang" src="../../.github/logo-light.svg" width="420">
  </picture>
  <p>Compile templates in memory without Tokio, files or HTTP.</p>
</div>

<div align="center">

[![release-v0.3.0](https://img.shields.io/badge/release-v0.3.0-5865f2)](https://github.com/Discord-Components-Lang/dc-lang-rust/releases/tag/v0.3.0) [![Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-286a92)](../../LICENSE)

<a href="#dc-lang-core">dc-lang-core</a> · <a href="#diagnostics">Diagnostics</a>
</div>

---

## dc-lang-core

In an empty directory with Rust 2024 support, run

```sh
cargo init --bin --name hello_dc
cargo add dc-lang-core@0.3.0
```

Replace `src/main.rs` and run `cargo run`. Expect `Hi Ada`.

```rust
fn main() -> dc_lang_core::Result<()> {
    let program = dc_lang_core::compile(r#"message Hello(name: String) { text("Hi $name") }"#)?;
    let json = program.render("Hello", ("Ada",))?;
    assert_eq!(json["components"][0]["content"], "Hi Ada");
    println!("{}", json["components"][0]["content"].as_str().unwrap());
    Ok(())
}
```

## Diagnostics

Use `compile_detailed` for structured diagnostics or `compile` for text errors. `SPEC_VERSION` identifies the bundled language schema snapshot.

[Rust SDK](../../README.md)
