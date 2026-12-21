use aidoku::{
	Result,
	alloc::{string::String, vec::Vec},
	imports::defaults::defaults_get,
	prelude::*,
};

// settings keys
const LANGUAGES_KEY: &str = "languages";
const CONTENT_RATING_KEY: &str = "contentRating";
const MERGE_CHAPTERS_KEY: &str = "mergeChapters";
const PREFER_OFFICIAL_KEY: &str = "preferOfficial";

pub fn get_languages() -> Result<Vec<String>> {
	defaults_get::<Vec<String>>(LANGUAGES_KEY)
		.map(|langs| {
			langs
				.into_iter()
				.map(|lang| match lang.as_str() {
					"pt-BR" => "pt-br".into(),
					"es-419" => "es-la".into(),
					_ => lang,
				})
				.collect()
		})
		.ok_or(error!("Unable to fetch languages"))
}

pub fn get_content_ratings() -> Result<Vec<String>> {
	defaults_get::<Vec<String>>(CONTENT_RATING_KEY)
		.ok_or(error!("Unable to fetch default content ratings"))
}

pub fn merge_chapters() -> bool {
	defaults_get::<bool>(MERGE_CHAPTERS_KEY).unwrap_or(false)
}

pub fn prefer_official() -> bool {
	defaults_get::<bool>(PREFER_OFFICIAL_KEY).unwrap_or(true)
}
