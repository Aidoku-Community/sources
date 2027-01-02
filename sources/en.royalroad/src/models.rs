use crate::helpers;
use aidoku::{
	Chapter,
	alloc::{String, string::ToString},
	imports::std::parse_date_with_options,
	serde::Deserialize,
};

#[derive(Deserialize)]
#[serde(crate = "aidoku::serde", rename_all = "camelCase")]
pub struct StoryChapter {
	id: u32,
	title: String,
	date: String,
	pub is_unlocked: bool,
}

impl StoryChapter {
	pub fn into_chapter(self, story: &str) -> Chapter {
		let key = self.id.to_string();
		let (chapter_number, title) = helpers::parse_chapter_name(self.title.trim());
		Chapter {
			url: Some(helpers::chapter_url(story, &key)),
			key,
			title,
			chapter_number,
			date_uploaded: parse_date_with_options(
				self.date,
				"yyyy-MM-dd'T'HH:mm:ssXXX",
				"en_US_POSIX",
				"UTC",
			),
			locked: !self.is_unlocked,
			..Default::default()
		}
	}
}
