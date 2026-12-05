//! The Glide Book in three languages.
//!
//! [English](en) · [Українська](uk) · [Русский](ru)

#[doc = include_str!("../docs/en/book.md")]
pub mod en {}

#[doc = include_str!("../docs/uk/book.md")]
pub mod uk {}

#[doc = include_str!("../docs/ru/book.md")]
pub mod ru {}
