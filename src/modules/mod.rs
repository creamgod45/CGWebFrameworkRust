//! The PHP app's business modules (controllers, view composers, Linker components and their
//! views), ported module by module.

pub mod account;
pub mod budget;
pub mod customer;
pub mod file;
pub mod issue;
pub mod issue_admin;
pub mod note;
pub mod ticket;
pub mod warehouse;

/// Registers the modules' render fragments and Linker components.
pub fn register() {
    account::register();
    budget::register();
    customer::register();
    file::register();
    issue::register();
    issue_admin::register();
    note::register();
    ticket::register();
    warehouse::register();
}
