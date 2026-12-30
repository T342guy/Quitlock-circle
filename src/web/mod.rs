//! The website, and the address phones talk to.

mod account_pages;
mod assets;
mod change_pages;
mod editor;
mod leader_pages;
mod pages;
mod parts;
mod phone_pages;
mod serve;
mod server_pages;
mod shell;
mod sign_in_pages;
mod site;
mod visit;
mod words;

pub use serve::serve;
pub use site::router;
