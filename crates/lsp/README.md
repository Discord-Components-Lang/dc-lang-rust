<div align="center">
  <p><a href="README.ru.md">Русский</a> · <strong>English</strong></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="../../.github/logo-light.svg">
    <img alt="DC Lang" src="../../.github/logo-light.svg" width="420">
  </picture>
  <p>One local language server for IntelliJ Platform and VS Code.</p>
</div>

<div align="center">

[![release-v0.3.0](https://img.shields.io/badge/release-v0.3.0-5865f2)](https://github.com/Discord-Components-Lang/dc-lang-rust/releases/tag/v0.3.0) [![Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-286a92)](../../LICENSE)

<a href="#build-dcl-lsp">Build dcl-lsp</a> · <a href="#editor-contract">Editor contract</a> · <a href="#extension-requests">Extension requests</a>
</div>

---

## Build dcl-lsp

A local language server for .dc files in IntelliJ Platform and VS Code. Build and test from the Rust repository root.

```sh
cargo build --locked --release -p dc-lang-lsp
cargo test --locked -p dc-lang-lsp
```

Launch `target/release/dcl-lsp` without arguments. The server uses the bundled compiler and schema. Supply workspaceFolders or rootUri to index local .dc files. Send workspace/didChangeWatchedFiles after disk changes. Open documents override disk snapshots. No network access.

## Editor contract

1. Start a child process with separate stdin, stdout and stderr. Frame each JSON-RPC 2.0 message as `Content-Length: N\r\n\r\n` followed by N UTF-8 bytes. The maximum incoming body is 32 MiB. Keep logs on stderr.
2. Send `initialize`, read `capabilities` and `experimental.dcl` (contract 1), then notify `initialized`. Register language ID `dc` for `*.dc`. For VS Code use a stdio language client with a dc document selector. For IntelliJ map the DC file type to the same executable and use the IDE document modification sequence for versions. Use increasing signed 32-bit integers per open URI.
3. Notify `textDocument/didOpen` with full text. Send `didChange` before requesting editor features or previews. Synchronization kind 2 accepts sequential range edits or whole replacements. Positions are zero-based UTF-16, ends exclusive, CRLF counts once. Invalid edits reject the entire batch. Old versions are ignored. Close with `didClose`. After a restart reopen each current buffer.
4. Use `textDocument/publishDiagnostics` for the first compiler error (DC001–DC004). A valid change or close clears diagnostics. Ignore outdated versions. Display preview errors separately.
5. Request `shutdown`, wait for null, then notify `exit`. Early exit returns status 1.

The server provides completion, hover, signatureHelp, definition, references, prepareRename, rename, formatting, semanticTokens/full, codeAction, foldingRange and documentSymbol. Read the semantic token legend from initialization. Formatting adjusts indentation using insertSpaces and tabSize, preserving line endings and multiline strings. Quick fixes cover spelling and delimiters when the edit compiles. The index tolerates partial input. Rename requires successful compilation before and after the edit and unchanged bindings. Apply edits only to the same buffer revision. Definitions follow explicit imports. Rename stays local. External argument keys and template callers remain the client's responsibility.

## Extension requests

All except `dcl/version` require `textDocument: {uri, version?}` for an open buffer. Each document result includes its numeric `version`. Requests selecting a `template` take its exact name and return `template` and `kind` (message or modal). Pass `args` as a named object, positional array or single scalar. Omission or null supplies no arguments.

| Method | Additional input | Result fields |
| --- | --- | --- |
| `dcl/version` | none | `server`, `spec` (version strings), `protocol` (1) |
| `dcl/templates` | none | `templates` sorted by name, each with `name` and `kind` |
| `dcl/parameters` | `template` | Ordered `parameters` with `name`, `type`, `required`. Fixed modal headers excluded. `structures` maps each struct name to ordered fields with `name` and `type` |
| `dcl/render` | `template`, optional `args` | `payload` from the core renderer |
| `dcl/preview` | same | Same `payload` for the editor to display locally |
| `dcl/exportJson` | same | `json` as pretty-printed text for the client to save or copy |

For an open buffer containing `message Hello(name: String) { text("Hi $name") }` the unframed exchange is

```json
{"jsonrpc":"2.0","id":7,"method":"dcl/preview","params":{"textDocument":{"uri":"untitled:hello.dc","version":3},"template":"Hello","args":{"name":"Ada"}}}
```

```json
{"jsonrpc":"2.0","id":7,"result":{"version":3,"template":"Hello","kind":"message","payload":{"flags":32768,"components":[{"type":10,"id":1,"content":"Hi Ada"}]}}}
```

Send the latest version and discard stale responses, including responses to earlier argument changes. Error -32801 means the requested version differs. Error -32602 indicates invalid parameters, a closed URI or unknown template. Error -32010 includes `data.version` and `data.diagnostics` for compilation failure. Error -32011 carries the renderer's explanation in `message`. The server processes messages sequentially. Debounce previews in the client.

[Rust SDK](../../README.md)
