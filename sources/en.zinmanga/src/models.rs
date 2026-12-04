use aidoku::{
	Chapter,
	alloc::{String, Vec, format},
	imports::std::parse_date_with_options,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ChaptersResponse {
	pub data: ChapterList,
}

#[derive(Deserialize)]
pub struct ChapterList {
	pub chapters: Vec<ZinChapter>,
	pub last_page: i32,
}

#[derive(Deserialize)]
pub struct ZinChapter {
	chapter_num: Option<f32>,
	chapter_name: String,
	chapter_slug: String,
	updated_at: Option<String>,
}

impl ZinChapter {
	pub fn into_chapter(self, base_url: &str, manga_key: &str) -> Chapter {
		let key = format!("{}/{}", manga_key.trim_end_matches('/'), self.chapter_slug);
		Chapter {
			url: Some(format!("{base_url}{key}")),
			key,
			title: madara::helpers::chapter_title(self.chapter_name, self.chapter_num),
			chapter_number: self.chapter_num,
			date_uploaded: self.updated_at.and_then(|date| {
				parse_date_with_options(
					date,
					"yyyy-MM-dd'T'HH:mm:ss.SSSSSSXXXXX",
					"en_US_POSIX",
					"UTC",
				)
			}),
			..Default::default()
		}
	}
}
