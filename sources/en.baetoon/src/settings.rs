use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

fn names(key: &str) -> Vec<String> {
	defaults_get::<Vec<String>>(key)
		.unwrap_or_default()
		.into_iter()
		.map(|name| name.trim().to_lowercase())
		.filter(|name| !name.is_empty())
		.collect()
}

pub fn excluded_tags() -> Vec<String> {
	["excludedGenres", "excludedTags"]
		.iter()
		.filter_map(|key| defaults_get::<Vec<String>>(key))
		.flatten()
		.collect()
}

pub fn excluded_authors() -> Vec<String> {
	names("excludedAuthors")
}

pub fn blocked_sources() -> Vec<String> {
	names("blockedSources")
}

pub fn deduplication() -> String {
	defaults_get::<String>("deduplicateChapters").unwrap_or_else(|| "source".into())
}
