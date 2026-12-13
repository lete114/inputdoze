//! InputDoze core business models.
//!
//! This crate holds the product-level domain logic that stays decoupled from the
//! UI, input control, and platform layers:
//!
//! - [`session`] — Doze session model, modes, and end reasons.
//! - [`device`] — input device kinds and per-device execution status.
//! - [`capability`] — capability registry (which features are usable per platform).
//! - [`input_adapter`] — abstraction core depends on; concrete adapters live in the `input` crate.
//! - [`state_machine`] — pure session state machine.
//! - [`controller`] — product command/event dispatch and unified recovery.
//!
//! Reference: the technical specification §3.1 (core), §4.

pub mod capability;
pub mod controller;
pub mod device;
pub mod input_adapter;
pub mod session;
pub mod state_machine;
