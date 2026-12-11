mod deep_link;
mod details;
mod list;

pub use deep_link::handle_deep_link;
pub use details::{RumanhuaDetailsHtml, build_chapters};
pub use list::{parse_listing, parse_search};
