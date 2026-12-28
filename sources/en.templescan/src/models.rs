use crate::helpers::series_url;
use aidoku::{
	Chapter, ContentRating, Manga, MangaStatus,
	alloc::{String, Vec, string::ToString},
	imports::std::parse_date_with_options,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Comic {
	pub title: String,
	pub series_slug: String,
	pub series_type: String,
	pub thumbnail: Option<String>,
	pub status: Option<String>,
	pub badge: Option<String>,
	#[serde(default)]
	pub adult: bool,
	pub author: Option<String>,
	pub description: Option<String>,
	pub alternative_names: Option<String>,
	pub created_at: Option<String>,
	pub update_chapter: Option<String>,
	#[serde(default)]
	pub total_views: u64,
	#[serde(default)]
	pub tag_series: Vec<TagEntry>,
	#[serde(default, rename = "Chapter")]
	pub chapters: Vec<ComicChapter>,
}

#[derive(Deserialize)]
pub struct TagEntry {
	pub tag: Tag,
}

#[derive(Deserialize)]
pub struct Tag {
	pub name: String,
}

impl Comic {
	pub fn tags(&self) -> impl Iterator<Item = &str> {
		self.tag_series.iter().map(|entry| entry.tag.name.trim())
	}

	// `query` is in lowercase, or the slug of a pasted link.
	pub fn matches(&self, query: &str) -> bool {
		self.series_slug == query
			|| self.title.to_lowercase().contains(query)
			|| self
				.alternative_names
				.as_ref()
				.is_some_and(|names| names.to_lowercase().contains(query))
	}
}

impl From<Comic> for Manga {
	fn from(comic: Comic) -> Self {
		// The catalogue marks adult series with a tag, and some home rows only with a badge.
		let adult = comic.adult
			|| comic.badge.as_ref().is_some_and(|b| b.contains("+18"))
			|| comic.tags().any(|tag| tag == "+18");
		Self {
			url: Some(series_url(&comic.series_slug)),
			title: comic.title.trim().into(),
			cover: comic.thumbnail,
			status: match comic.status.as_deref() {
				Some("Ongoing") => MangaStatus::Ongoing,
				Some("Completed") => MangaStatus::Completed,
				Some("Hiatus") => MangaStatus::Hiatus,
				Some("Canceled" | "Dropped") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			},
			content_rating: if adult {
				ContentRating::NSFW
			} else {
				ContentRating::Unknown
			},
			key: comic.series_slug,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ComicChapter {
	pub chapter_slug: String,
	pub chapter_name: String,
	pub chapter_title: Option<String>,
	pub index: Option<String>,
	pub created_at: Option<String>,
	pub price: i32,
}

impl From<ComicChapter> for Chapter {
	fn from(chapter: ComicChapter) -> Self {
		// "Chapter 41 - End Of Season 1", and at times "Chaper 49".
		let mut words = chapter.chapter_name.split_whitespace();
		let number = words
			.next()
			.filter(|word| word.get(..2).is_some_and(|w| w.eq_ignore_ascii_case("ch")))
			.and_then(|_| words.next()?.parse().ok());
		let label = if number.is_some() {
			let rest: Vec<_> = words.skip_while(|word| *word == "-").collect();
			rest.join(" ")
		} else {
			chapter.chapter_name.trim().to_string()
		};
		Self {
			key: chapter.chapter_slug,
			title: chapter
				.chapter_title
				.filter(|title| !title.trim().is_empty())
				.or(Some(label))
				.filter(|title| !title.is_empty()),
			chapter_number: number.or_else(|| chapter.index?.parse().ok()),
			date_uploaded: chapter.created_at.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			locked: chapter.price > 0,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ChapterPage {
	pub data: Vec<ComicChapter>,
	pub pagination: Pagination,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
	pub next_cursor: Option<String>,
}

#[derive(Deserialize)]
pub struct ReaderPages {
	pub images: Vec<String>,
}
