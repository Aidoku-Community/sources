use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

pub fn excluded_genres() -> Vec<String> {
	defaults_get::<Vec<String>>("excludedGenres").unwrap_or_default()
}

pub fn hide_locked() -> bool {
	defaults_get::<bool>("hideLocked").unwrap_or(true)
}

pub fn label_novels() -> bool {
	defaults_get::<bool>("labelNovels").unwrap_or(true)
}
