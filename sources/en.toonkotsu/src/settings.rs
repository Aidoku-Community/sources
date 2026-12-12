use crate::{baka::KINDS, filters::TAG_GROUPS, models::group_key};
use aidoku::{
	alloc::{String, Vec, format, vec},
	imports::defaults::defaults_get,
};

const DEFAULT_RATINGS: [&str; 2] = ["safe", "suggestive"];
const ORIGINS: [&str; 4] = ["ja", "ko", "zh", "en"];

fn stored_list(key: &str, default: &[&str]) -> Vec<String> {
	defaults_get::<Vec<String>>(key)
		.unwrap_or_else(|| default.iter().map(|value| (*value).into()).collect())
}

/// The setting folds the site's erotica and pornographic ratings into one adult choice.
pub fn content_ratings() -> Vec<String> {
	stored_list("contentRatings", &DEFAULT_RATINGS)
		.into_iter()
		.flat_map(|rating| match rating.as_str() {
			"adult" => vec!["erotica".into(), "pornographic".into()],
			"safe" | "suggestive" => vec![rating],
			_ => Vec::new(),
		})
		.collect()
}

pub fn origins() -> Vec<String> {
	stored_list("origins", &ORIGINS)
}

pub fn native_titles() -> bool {
	defaults_get::<String>("titleLanguage").as_deref() == Some("native")
}

pub fn original_covers() -> bool {
	defaults_get::<String>("coverEdition").as_deref() == Some("original")
}

pub fn show_spoiler_tags() -> bool {
	defaults_get::<bool>("showSpoilerTags").unwrap_or_default()
}

pub fn deduplicate_chapters() -> bool {
	defaults_get::<bool>("deduplicateChapters").unwrap_or_default()
}

pub fn popular_period() -> String {
	defaults_get::<String>("popularPeriod").unwrap_or_else(|| "week".into())
}

pub fn genre_spotlight() -> Option<String> {
	defaults_get::<String>("genreSpotlight").filter(|genre| genre != "rotate")
}

pub fn publisher_spotlight() -> Option<String> {
	defaults_get::<String>("publisherSpotlight").filter(|publisher| publisher != "rotate")
}

pub fn best_of_year() -> String {
	defaults_get::<String>("bestOfYear").unwrap_or_else(|| "this".into())
}

pub fn most_read_period() -> String {
	defaults_get::<String>("mostReadPeriod").unwrap_or_else(|| "all".into())
}

pub fn home_sections() -> Option<Vec<String>> {
	defaults_get::<Vec<String>>("homeSections")
}

pub fn blocked_tags_key(group: &str) -> String {
	format!("blockedTags.{group}")
}

pub fn blocked_tags() -> Vec<String> {
	TAG_GROUPS
		.iter()
		.filter_map(|(group, _)| defaults_get::<Vec<String>>(&blocked_tags_key(group)))
		.flatten()
		.collect()
}

pub fn blocked_detailed_tags_key(kind: u16) -> String {
	format!("blockedDetailedTags.{kind}")
}

pub fn blocked_detailed_tags() -> Vec<String> {
	KINDS
		.iter()
		.filter_map(|kind| defaults_get::<Vec<String>>(&blocked_detailed_tags_key(kind.id)))
		.flatten()
		.collect()
}

pub fn blocked_groups() -> Vec<String> {
	defaults_get::<Vec<String>>("blockedGroups")
		.unwrap_or_default()
		.iter()
		.map(|name| group_key(name))
		.filter(|name| !name.is_empty())
		.collect()
}

pub fn blocked_publishers() -> Vec<String> {
	defaults_get::<Vec<String>>("blockedPublishers").unwrap_or_default()
}
