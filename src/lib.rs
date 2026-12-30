//! QuitLock Circle: a group's own server for QuitLock. Members' phones
//! report to it, and leaders approve changes from far away
//! (README.md). The program is `src/main.rs`; this library is for
//! it and its tests, and promises nothing to anyone else.

pub mod backup;
pub mod group;
pub mod health;
pub mod key_proof;
pub mod leader_desk;
pub mod limits;
pub mod logs;
pub mod meters;
pub mod phone_desk;
pub mod problem;
pub mod settings;
pub mod store;
pub mod times;
pub mod web;
