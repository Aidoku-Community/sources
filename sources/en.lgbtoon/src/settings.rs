use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

fn choice(key: &str) -> Option<String> {
	defaults_get::<String>(key).filter(|value| value != "all")
}

pub fn subgenre() -> Option<String> {
	choice("subgenre")
}

pub fn format() -> Option<String> {
	choice("format")
}

pub fn excluded_tags() -> Vec<String> {
	["excludedGenres", "excludedTags"]
		.iter()
		.filter_map(|key| defaults_get::<Vec<String>>(key))
		.flatten()
		.collect()
}

pub fn excluded_creators() -> Vec<String> {
	defaults_get::<Vec<String>>("excludedCreators")
		.unwrap_or_default()
		.into_iter()
		.map(|name| name.trim().to_lowercase())
		.filter(|name| !name.is_empty())
		.collect()
}

pub fn deduplicate_chapters() -> bool {
	defaults_get::<bool>("deduplicateChapters").unwrap_or_default()
}
