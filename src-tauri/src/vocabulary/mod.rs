pub(crate) mod commands;
mod contextual;
mod matcher;
mod normalize;
pub mod repo;
mod validate;

pub(crate) use contextual::Contextual;
pub use matcher::apply;
pub use normalize::normalize;
pub use validate::{validate, Draft, VocabError};

#[derive(Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub term: String,
    pub variants: Vec<String>,
    pub note: String,
    pub enabled: bool,
    pub contextual: bool,
    pub source: String,
    pub created_at: i64,
}

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Outcome {
    pub text: String,
    pub applied: Vec<Applied>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Applied {
    pub from: String,
    pub to: String,
    pub start: usize,
    pub end: usize,
}
