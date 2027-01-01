//! Editable document and scene facade. Native inputs, operations and history
//! are kept separate from the evaluated construction.
mod arrange;
mod clipboard;
mod document;
mod edit;
mod editor;
mod scene;

pub use arrange::ArrangeMode;
pub use clipboard::Clipboard;
pub(crate) use document::check_color;
pub use document::{Document, Item, MathFont, PublicationScale};
pub use edit::Edit;
pub use editor::Editor;
pub use scene::Scene;
