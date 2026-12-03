//! The application's render fragments and Linker components. [`register`] runs once at startup.

mod clock;
mod counter;
mod greeter;

pub use counter::Counter;
pub use greeter::Greeter;

/// Registers every render fragment and Linker component: only registered names can be called.
pub fn register() {
    cg_component::runtime::render::register(clock::NAME, clock::render);
    cg_component::runtime::linker::register::<Counter>();
    cg_component::runtime::linker::register::<Greeter>();
    cg_component::runtime::linker::register::<cg_component::CardLinker>();
}

pub mod render;
