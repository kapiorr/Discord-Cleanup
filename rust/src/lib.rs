//! Discord Cleaner Bot - automatically deletes old messages from channels.

// `serenity::Error` is large; boxing it everywhere would only add noise.
#![allow(clippy::result_large_err)]

pub mod cleanup;
pub mod commands;
pub mod config;
pub mod duration;
pub mod health;
pub mod i18n;
pub mod net;
pub mod translations;
