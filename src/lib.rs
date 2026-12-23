//! PrivacyForge: Windows privacy settings and built-in app cleanup, with a
//! preview of every change and full undo.
//!
//! The logic lives in this library so that it can be unit-tested; `main.rs`
//! only parses the command line.
pub mod apply;
pub mod apps;
pub mod backend;
pub mod catalog;
pub mod demo;
pub mod elevate;
pub mod engine;
pub mod journal;
pub mod live;
pub mod model;
pub mod profile;
pub mod report;
pub mod selftest;
pub mod settings;
pub mod sys;
#[cfg(test)]
mod tests;
pub mod ui;
