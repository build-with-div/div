//! The errors that web APIs throw, by name.

use std::fmt;

/// An error that a web API throws, named as script sees it: a `DOMException`
/// name such as `IndexSizeError`, or an ECMAScript error (`TypeError`,
/// `RangeError`) where the IDL throws one of those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DomException {
    name: &'static str,
}

impl DomException {
    /// `EncodingError`.
    pub const ENCODING: Self = Self::new("EncodingError");
    /// `IndexSizeError`.
    pub const INDEX_SIZE: Self = Self::new("IndexSizeError");
    /// `InvalidAccessError`.
    pub const INVALID_ACCESS: Self = Self::new("InvalidAccessError");
    /// `InvalidStateError`.
    pub const INVALID_STATE: Self = Self::new("InvalidStateError");
    /// `NotSupportedError`.
    pub const NOT_SUPPORTED: Self = Self::new("NotSupportedError");
    /// `SecurityError`.
    pub const SECURITY: Self = Self::new("SecurityError");
    /// `UnknownError`.
    pub const UNKNOWN: Self = Self::new("UnknownError");
    /// `SyntaxError`.
    pub const SYNTAX: Self = Self::new("SyntaxError");
    /// ECMAScript's `RangeError`.
    pub const RANGE: Self = Self::new("RangeError");
    /// ECMAScript's `TypeError`.
    pub const TYPE: Self = Self::new("TypeError");

    const fn new(name: &'static str) -> Self {
        Self { name }
    }

    /// The error's name, as `error.name` reads in script.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

impl fmt::Display for DomException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl std::error::Error for DomException {}

impl From<div_canvas::CanvasError> for DomException {
    fn from(error: div_canvas::CanvasError) -> Self {
        Self::new(error.name())
    }
}
