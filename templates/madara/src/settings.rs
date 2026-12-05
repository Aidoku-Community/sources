use aidoku::{alloc::String, imports::defaults::defaults_get};

pub fn show_locked() -> bool {
	defaults_get::<bool>("showLocked").unwrap_or(false)
}

// The site's own Adult content values: "0" hides adult titles, "1" shows only them.
pub fn adult_content() -> String {
	defaults_get::<String>("adultContent").unwrap_or_default()
}
