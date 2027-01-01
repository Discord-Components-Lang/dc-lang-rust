<div align="center">
  <p><strong>Русский</strong> · <a href="README.md">English</a></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="../../.github/logo-light.svg">
    <img alt="DC Lang" src="../../.github/logo-light.svg" width="420">
  </picture>
  <p>Компилируйте шаблоны в памяти без Tokio, файлов и HTTP.</p>
</div>

<div align="center">

[![release-v0.3.0](https://img.shields.io/badge/release-v0.3.0-5865f2)](https://github.com/Discord-Components-Lang/dc-lang-rust/releases/tag/v0.3.0) [![Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-286a92)](../../LICENSE)

<a href="#dc-lang-core">dc-lang-core</a> · <a href="#диагностика">Диагностика</a>
</div>

---

## dc-lang-core

В пустом каталоге с поддержкой Rust 2024 выполните

```sh
cargo init --bin --name hello_dc
cargo add dc-lang-core@0.3.0
```

Замените содержимое `src/main.rs` и выполните `cargo run`. Ожидаемый вывод — `Hi Ada`.

```rust
fn main() -> dc_lang_core::Result<()> {
    let program = dc_lang_core::compile(r#"message Hello(name: String) { text("Hi $name") }"#)?;
    let json = program.render("Hello", ("Ada",))?;
    assert_eq!(json["components"][0]["content"], "Hi Ada");
    println!("{}", json["components"][0]["content"].as_str().unwrap());
    Ok(())
}
```

## Диагностика

Для структурированных ошибок используйте `compile_detailed`, для текстовых — `compile`. Версию встроенного снимка схемы задаёт `SPEC_VERSION`.

[Rust SDK](../../README.ru.md)
