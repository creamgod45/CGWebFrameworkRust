//! Linker components and render fragments ported from the PHP app's demo pages
//! (`app/Http/LinkerComponents`, the `CanRenderCallSafely` controllers).

pub mod actions;
pub mod budget;
pub mod customer;
pub mod issue;
pub mod issue_admin;
pub mod shop_demo;
pub mod table_demo;
mod test;
pub mod ticket;
pub mod validation;
pub mod warehouse;
pub mod warehouse_transfer;

pub use shop_demo::ShopDemoLinker;
pub use table_demo::{TableDemoStatefulLinker, TableDemoStatelessLinker};
pub use test::TestLinker;
pub use warehouse_transfer::WarehouseTransferLinker;

use cg_component::runtime::{linker, render};

use crate::http::handlers::{calculator_demo, render_demo};

/// Registers the demo pages' render fragments and Linker components.
pub fn register() {
    render::register(render_demo::NAME, render_demo::render);
    render::register(calculator_demo::NAME, calculator_demo::render);
    render::register(test::SPEC1, test::spec1);
    render::register(warehouse_transfer::FRAGMENTS, warehouse_transfer::fragments);
    render::register(table_demo::FRAGMENT, table_demo::render);
    render::register(
        crate::demo::shop::FRAGMENT,
        crate::http::handlers::shop_demo::recommendations,
    );

    linker::register::<TestLinker>();
    linker::register::<WarehouseTransferLinker>();
    linker::register::<TableDemoStatelessLinker>();
    linker::register::<TableDemoStatefulLinker>();
    linker::register::<ShopDemoLinker>();
}
