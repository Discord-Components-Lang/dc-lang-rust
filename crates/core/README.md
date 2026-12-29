# dc-lang-core

Compile and render DC Lang in memory without Tokio, file access or HTTP. Pass UTF-8 source to `compile_detailed` for structured diagnostics, or `compile` for the text error API.

```rust
let program = dc_lang_core::compile(r#"message Hello(name: String) { text("Hi $name") }"#)?;
let json = program.render("Hello", ("Ada",))?;
assert_eq!(json["components"][0]["content"], "Hi Ada");
# Ok::<(), dc_lang_core::Error>(())
```

`SPEC_VERSION` identifies the language contract. The bundled schema is a snapshot for standalone builds.
