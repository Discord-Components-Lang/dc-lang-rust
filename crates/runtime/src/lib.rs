#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
pub use dc_lang_core::{Error, Result, Value};
use dc_lang_core::{Kind, Program, compile};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
mod api;
mod engine;
pub use api::*;
pub use engine::*;
fn fail<T>(s: impl Into<String>) -> Result<T> {
    Err(Error(s.into()))
}
fn require(ok: bool, s: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { fail(s) }
}
type Obj = serde_json::Map<String, Value>;
