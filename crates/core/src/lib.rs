//! Low-level building blocks for reading AI usage.
//!
//! Every block is small, pure and tested on its own. Randomness and time are always passed in
//! by the caller, so nothing here touches the network, the file system or the clock.

pub mod backoff;
pub mod breaker;
pub mod consent;
pub mod conversation;
pub mod cost;
pub mod daily;
pub mod detect;
pub mod egress;
pub mod extract;
pub mod fetch;
mod form;
pub mod health;
mod instant;
pub mod jsonl;
pub mod limits;
pub mod locallog;
pub mod mark;
pub mod plan;
pub mod question;
pub mod quota;
pub mod ratelimit;
pub mod recipe;
pub mod route;
pub mod saved;
pub mod snapshot;
pub mod window;
