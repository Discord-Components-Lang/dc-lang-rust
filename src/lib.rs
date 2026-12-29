//! Compile Discord Components V2 templates once and render them with Serde values.
//!
//! ```
//! let program = dcl::compile(r#"message Hello(name: String) { text("Hi $name") }"#)?;
//! let payload = program.render("Hello", ("Ada",))?;
//! assert_eq!(payload["components"][0]["content"], "Hi Ada");
//! # Ok::<(), dcl::Error>(())
//! ```
#![warn(missing_docs)]
pub use dc_lang_core::*;
pub use dc_lang_runtime::*;
/// Optional sending macros using the caller's Serenity HTTP client or Poise context.
#[cfg(feature = "discord")]
pub mod discord;
