use crate::VERIFY_COOKIE_KEY;
use aidoku::{
	alloc::{format, string::String, vec::Vec},
	imports::defaults::{DefaultValue, defaults_get, defaults_get_map, defaults_set},
};

const HIDE_NSFW_KEY: &str = "hideNSFW";
const THUMBNAIL_QUALITY_KEY: &str = "thumbnailQuality";
const DEDUPED_CHAPTER_KEY: &str = "dedupedChapter";

const HIDDEN_TYPES_KEY: &str = "hiddenTypes";
const HIDDEN_GENRES_KEY: &str = "hiddenGenres";
const HIDDEN_THEMES_KEY: &str = "hiddenThemes";

pub const VERIFY_KEY: &str = "verify";

const BASE_URL_KEY: &str = "url";
const DEFAULT_BASE_URL: &str = "https://comix.ws";

/// The mirror picked in the app; the first url in source.json until one is.
pub fn base_url() -> String {
	defaults_get::<String>(BASE_URL_KEY)
		.map(|url| url.trim_end_matches('/').into())
		.filter(|url: &String| !url.is_empty())
		.unwrap_or_else(|| DEFAULT_BASE_URL.into())
}

pub fn api_url() -> String {
	format!("{}/api/v1", base_url())
}

const PREFERRED_GROUP_KEY: &str = "preferredGroup";

/// Group whose version of a chapter last loaded after another version failed.
pub fn preferred_group(manga_key: &str) -> Option<String> {
	defaults_get::<String>(&format!("{PREFERRED_GROUP_KEY}.{manga_key}"))
		.filter(|group| !group.is_empty())
}

pub fn set_preferred_group(manga_key: &str, group: &str) {
	defaults_set(
		&format!("{PREFERRED_GROUP_KEY}.{manga_key}"),
		DefaultValue::String(group.into()),
	);
}

pub fn hide_nsfw() -> bool {
	defaults_get::<bool>(HIDE_NSFW_KEY).unwrap_or(true)
}

pub fn image_quality() -> String {
	defaults_get::<String>(THUMBNAIL_QUALITY_KEY).unwrap_or_default()
}

pub fn dedupchapter() -> bool {
	defaults_get::<bool>(DEDUPED_CHAPTER_KEY).unwrap_or(false)
}

pub fn hidden_types() -> Vec<String> {
	defaults_get::<Vec<String>>(HIDDEN_TYPES_KEY).unwrap_or_default()
}

pub fn hidden_terms() -> Vec<i32> {
	hidden_genres().into_iter().chain(hidden_themes()).collect()
}

fn hidden_genres() -> Vec<i32> {
	defaults_get::<Vec<String>>(HIDDEN_GENRES_KEY)
		.unwrap_or_default()
		.into_iter()
		.filter_map(|s| s.parse().ok())
		.collect()
}

fn hidden_themes() -> Vec<i32> {
	defaults_get::<Vec<String>>(HIDDEN_THEMES_KEY)
		.unwrap_or_default()
		.into_iter()
		.filter_map(|s| s.parse().ok())
		.collect()
}

pub fn reset_filters() {
	defaults_set(HIDDEN_TYPES_KEY, DefaultValue::Null);
	defaults_set(HIDDEN_GENRES_KEY, DefaultValue::Null);
	defaults_set(HIDDEN_THEMES_KEY, DefaultValue::Null);
}

pub fn get_verify_cookie() -> Option<String> {
	defaults_get_map(VERIFY_KEY)?
		.get(VERIFY_COOKIE_KEY)
		.cloned()
}
