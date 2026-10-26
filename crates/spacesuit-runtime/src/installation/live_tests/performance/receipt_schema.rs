//! Retained receipt shape for historical timing diagnostics; this does not install a sink.
use serde::Deserialize;

pub(super) const MAX_RECORDS: usize = 128;
pub(super) const MAX_BYTES: usize = 65536;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record<'a> {
    pub version: u8,
    pub connection: u64,
    pub request: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub method: Option<&'a str>,
    pub stage: &'a str,
}
