use crate::{Params, helpers, settings};
use aidoku::{
	Chapter, Manga, Viewer,
	alloc::{String, Vec, vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use core::mem::take;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Paginated<T> {
	pub data: Vec<T>,
	pub meta: Meta,
}

#[derive(Deserialize)]
pub struct Meta {
	#[serde(alias = "lastPage")]
	pub last_page: i32,
}

#[derive(Deserialize)]
pub struct Banner {
	pub banner: String,
	#[serde(default)]
	pub is_hidden: bool,
	pub series: Series,
}

#[derive(Deserialize)]
pub struct Named {
	pub name: String,
}

#[derive(Deserialize)]
pub struct Series {
	pub title: String,
	pub series_slug: String,
	pub series_type: Option<String>,
	pub thumbnail: Option<String>,
	pub description: Option<String>,
	pub status: Option<String>,
	pub latest: Option<String>,
	pub tags: Option<Vec<Named>>,
	pub author: Option<String>,
	pub authors: Option<Vec<Named>>,
	#[serde(default)]
	pub chapters: Vec<SeriesChapter>,
	#[serde(default)]
	pub free_chapters: Vec<SeriesChapter>,
	#[serde(default)]
	pub paid_chapters: Vec<SeriesChapter>,
}

impl Series {
	pub fn card(&self, params: &Params, label_novels: bool) -> Manga {
		let title = self.title.trim();
		let is_novel = self.series_type.as_deref() == Some("Novel");
		Manga {
			key: self.series_slug.clone(),
			title: if label_novels && is_novel && !title.ends_with("(Novel)") {
				format!("{title} (Novel)")
			} else {
				title.into()
			},
			cover: self
				.thumbnail
				.as_deref()
				.map(|url| helpers::cover_url(params, url)),
			status: self
				.status
				.as_deref()
				.map(helpers::status)
				.unwrap_or_default(),
			content_rating: params
				.content_rating
				.or_else(|| self.tags.as_deref().map(helpers::content_rating))
				.unwrap_or_default(),
			..Default::default()
		}
	}

	// The site's own text: a big scroller shows Markdown as it is written
	pub fn featured(self, params: &Params, label_novels: bool) -> Manga {
		let manga = self.card(params, label_novels);
		Manga {
			description: self.description,
			// A card shows its rating and tags only when it has a tag
			tags: self
				.tags
				.map(tag_names)
				.or_else(|| self.series_type.map(|kind| vec![kind])),
			..manga
		}
	}

	pub fn into_details(self, params: &Params) -> Manga {
		let manga = self.card(params, settings::label_novels());
		Manga {
			url: Some(helpers::manga_url(params, &manga.key)),
			description: self.description.as_deref().and_then(helpers::description),
			authors: self
				.authors
				.map(|authors| authors.into_iter().map(|author| author.name).collect())
				.or_else(|| self.author.as_deref().map(helpers::credits)),
			tags: self.tags.map(tag_names),
			viewer: if self.series_type.as_deref() == Some("Comic") {
				Viewer::Webtoon
			} else {
				Viewer::Unknown
			},
			..manga
		}
	}

	pub fn newest_chapter(&mut self, show_locked: bool) -> Option<Chapter> {
		let paid = take(&mut self.paid_chapters)
			.into_iter()
			.map(|chapter| Chapter {
				locked: true,
				..chapter.into()
			});
		let listed = take(&mut self.chapters)
			.into_iter()
			.chain(take(&mut self.free_chapters))
			.map(Chapter::from);
		paid.chain(listed)
			.find(|chapter| show_locked || !chapter.locked)
	}
}

fn tag_names(tags: Vec<Named>) -> Vec<String> {
	let mut names: Vec<String> = tags.into_iter().map(|tag| tag.name).collect();
	names.sort_unstable();
	names.dedup();
	names
}

// A number in some lists and text in others
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Index {
	Number(f32),
	Text(String),
}

#[derive(Deserialize)]
pub struct SeriesChapter {
	pub chapter_slug: String,
	pub chapter_name: String,
	pub chapter_title: Option<String>,
	pub chapter_thumbnail: Option<String>,
	pub index: Option<Index>,
	#[serde(default)]
	pub price: i32,
	#[serde(alias = "available_at")]
	pub created_at: Option<String>,
}

impl From<SeriesChapter> for Chapter {
	fn from(chapter: SeriesChapter) -> Self {
		let name = chapter.chapter_name.trim();
		let is_digit = |c: char| c.is_ascii_digit() || c == '.';
		// "Chapter 186 - END" and "Prologue" say more than the number does
		let (number, label) = name.strip_prefix("Chapter").map_or(("", name), |rest| {
			let rest = rest.trim_start();
			let label = rest.trim_start_matches(is_digit);
			(
				&rest[..rest.len() - label.len()],
				label.trim_start_matches([' ', '-', ':']),
			)
		});
		let mut parts = vec![label];
		parts.extend(chapter.chapter_title.as_deref().map(str::trim));
		parts.retain(|part| !part.is_empty());
		parts.dedup();
		let title = parts.join(" - ");
		Self {
			title: (!title.is_empty()).then_some(title),
			chapter_number: match chapter.index {
				Some(Index::Number(index)) => Some(index),
				Some(Index::Text(index)) => index.parse().ok(),
				None => number.parse().ok(),
			},
			date_uploaded: chapter.created_at.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			thumbnail: chapter.chapter_thumbnail,
			locked: chapter.price > 0,
			key: chapter.chapter_slug,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct Reader {
	#[serde(default)]
	pub paywall: bool,
	pub chapter: ReaderChapter,
}

#[derive(Deserialize)]
pub struct ReaderChapter {
	pub chapter_data: Option<ChapterData>,
	pub chapter_content: Option<String>,
}

#[derive(Deserialize)]
pub struct ChapterData {
	pub images: Option<Vec<String>>,
}
