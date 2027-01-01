use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

pub fn show_nsfw() -> bool {
	defaults_get::<bool>("showNsfw").unwrap_or_default()
}

pub fn show_yaoi() -> bool {
	defaults_get::<bool>("showYaoi").unwrap_or_default()
}

pub fn excluded_genres() -> Vec<String> {
	defaults_get::<Vec<String>>("excludedGenres").unwrap_or_default()
}
