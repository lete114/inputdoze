//! Input adapter (spec §3.1 `input`).
//!
//! This crate sits between product business logic and the raw-input layer:
//!
//! - translates device selection and input configuration,
//! - starts and stops input control sessions,
//! - aggregates per-device start results,
//! - converts the underlying errors into product-level errors.
//!
//! Concrete platform implementations live under the `platform` crate; the
//! traits in this crate define the contract both sides share.

pub mod adapter;
pub mod raw_input;
#[cfg(target_os = "windows")]
mod windows_raw_input;
