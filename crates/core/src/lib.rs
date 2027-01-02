#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
use serde::Serialize;
pub use serde_json::Value;
use serde_json::{Map, json};
use std::collections::{HashMap, HashSet};

mod components;
mod import;
pub use import::{
    ImportWarning, Imported, import_file, import_json, import_json_normalized, import_reader,
};
#[rustfmt::skip]
mod schema;
pub use schema::SPEC_VERSION;
mod diagnostic;
pub use diagnostic::{Diagnostic, Position};

mod lexer;
mod modules;
mod parser;
pub use modules::*;
mod runtime;
mod token;

use parser::*;
pub use parser::{Program, compile, compile_detailed};

/// A compilation, rendering, configuration, or transport failure.
#[derive(Debug, Clone)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self(e.to_string())
    }
}
/// Result returned by compiler, engine, and payload helpers.
pub type Result<T> = std::result::Result<T, Error>;
fn fail<T>(s: impl Into<String>) -> Result<T> {
    Err(Error(s.into()))
}
fn require(ok: bool, s: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { fail(s) }
}
type Obj = Map<String, Value>;

#[doc(hidden)]
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Render,
    Message,
    Ephemeral,
    Modal,
    Response,
    Private,
    Update,
    Open,
}
impl Kind {
    pub fn apply(self, p: &Program, name: &str, args: Value) -> Result<Value> {
        let t = p
            .templates
            .get(name)
            .ok_or_else(|| Error(format!("unknown template {name}")))?;
        require(
            self == Self::Render || t.modal == matches!(self, Self::Modal | Self::Open),
            "template kind mismatch",
        )?;
        let mut data = p.execute(name, args)?;
        if matches!(self, Self::Private | Self::Ephemeral) {
            data["flags"] = json!(32768 | 64)
        }
        let code = match self {
            Self::Response | Self::Private => 4,
            Self::Update => 7,
            Self::Open => 9,
            _ => return Ok(data),
        };
        Ok(json!({"type":code,"data":data}))
    }
}

/// Compiler metadata for tools. Includes invalid lexemes and skips trivia.
pub fn token_ranges(source: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    use logos::Logos;
    token::Token::lexer(source).spanned().map(|(_, span)| span)
}

/// Bundled language contract, including component children and aliases.
pub const SCHEMA_JSON: &str = include_str!("../schema.json");

/// Allowed arguments in positional order, accounting for aliases and context.
pub fn component_fields(parent: &str, name: &str, modal: bool) -> Result<Vec<&'static str>> {
    components::fields(parent, name, modal)
}

/// Public input of a compiled template.
#[derive(Serialize)]
pub struct Parameter<'a> {
    /// Argument key.
    pub name: &'a str,
    /// Explicit or inferred DC type.
    #[serde(rename = "type")]
    pub ty: &'a str,
    /// True when no default expression is available.
    pub required: bool,
}

impl Program {
    /// Iterate over file-local structure names and their ordered (field, type) pairs.
    pub fn structures(&self) -> impl Iterator<Item = (&str, &[(String, String)])> {
        self.types
            .iter()
            .map(|(name, fields)| (name.as_str(), fields.as_slice()))
    }

    /// Return the template kind and ordered inputs, excluding fixed modal headers.
    pub fn signature(&self, name: &str) -> Option<(&'static str, Vec<Parameter<'_>>)> {
        let t = self.templates.get(name)?;
        Some((
            if t.modal { "modal" } else { "message" },
            Self::parameters(t),
        ))
    }

    /// Inputs of a file-local component, for editor tooling only.
    pub fn component_parameters(&self, name: &str) -> Option<Vec<Parameter<'_>>> {
        self.fragments.get(name).map(Self::parameters)
    }

    fn parameters(t: &Template) -> Vec<Parameter<'_>> {
        t.params
            .iter()
            .filter(|p| !p.header)
            .map(|p| Parameter {
                name: &p.name,
                ty: &p.ty,
                required: p.default.is_none(),
            })
            .collect()
    }
}
