pub mod actions;
mod app;
pub mod cg;
pub mod config;
pub mod console;
pub mod demo;
pub mod dom_transport;
pub mod events;
pub mod filedrop;
pub mod http;
pub mod lang;
pub mod linker;
pub mod listeners;
pub mod menu;
pub mod models;
pub mod modules;
pub mod notify;
pub mod pagination;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod storage;
pub mod support;
pub mod testing;

pub use app::{configure, create};
