use crate::{helpers, markdown};
use aidoku::{
	Chapter, Manga, MangaStatus, Viewer,
	alloc::{String, Vec},
	imports::{html::Html, std::parse_date_with_options},
	prelude::*,
	serde::Deserialize,
};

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
pub struct Collection {
	pub series: Vec<Series>,
}

#[derive(Deserialize)]
pub struct Rankings {
	pub new: Vec<Series>,
	pub ongoing: Ranking,
	pub completed: Ranking,
}

#[derive(Deserialize)]
pub struct Ranking {
	pub weekly: Vec<Series>,
	pub all: Vec<Series>,
}

#[derive(Deserialize)]
pub struct SeriesId {
	pub id: i32,
}

#[derive(Deserialize)]
pub struct Named {
	pub name: String,
}

#[derive(Deserialize)]
pub struct Series {
	pub title: String,
	pub series_slug: String,
	pub series_type: String,
	pub thumbnail: Option<String>,
	pub description: Option<String>,
	pub status: Option<String>,
	pub tags: Option<Vec<Named>>,
	pub authors: Option<Vec<Named>>,
	#[serde(default)]
	pub chapters: Vec<SeriesChapter>,
}

impl Series {
	pub fn manga(&self, label_novels: bool) -> Manga {
		let title = self.title.trim();
		Manga {
			key: self.series_slug.clone(),
			title: if label_novels && self.series_type == "Novel" && !title.ends_with("(Novel)") {
				format!("{title} (Novel)")
			} else {
				title.into()
			},
			cover: self.thumbnail.as_deref().map(helpers::cover_url),
			status: match self.status.as_deref() {
				Some("Ongoing") => MangaStatus::Ongoing,
				Some("Completed") => MangaStatus::Completed,
				Some("Hiatus") => MangaStatus::Hiatus,
				Some("Canceled" | "Dropped") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			},
			content_rating: self
				.tags
				.as_deref()
				.map(helpers::content_rating)
				.unwrap_or_default(),
			..Default::default()
		}
	}

	pub fn into_details(self, label_novels: bool) -> Manga {
		let names = |items: Vec<Named>| items.into_iter().map(|item| item.name).collect();
		let manga = self.manga(label_novels);
		Manga {
			url: Some(helpers::manga_url(&manga.key)),
			description: self
				.description
				.and_then(|html| Html::parse(html).ok()?.select_first("body"))
				.map(|body| markdown::parse(&body))
				.filter(|text| !text.is_empty()),
			authors: self.authors.map(names),
			tags: self.tags.map(|tags| {
				let mut tags: Vec<String> = names(tags);
				tags.sort_unstable();
				tags.dedup();
				tags
			}),
			viewer: if self.series_type == "Comic" {
				Viewer::Webtoon
			} else {
				Viewer::Unknown
			},
			..manga
		}
	}
}

// A number in the latest feed and text elsewhere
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
	pub price: i32,
	#[serde(alias = "available_at")]
	pub created_at: Option<String>,
}

impl From<SeriesChapter> for Chapter {
	fn from(chapter: SeriesChapter) -> Self {
		// "Chapter 186 - END" and "Prologue" say more than the number does
		let name = chapter.chapter_name.trim();
		let label = name.strip_prefix("Chapter").map_or(name, |rest| {
			rest.trim_start()
				.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
				.trim_start_matches([' ', '-', ':'])
		});
		let title = [label, chapter.chapter_title.as_deref().unwrap_or("").trim()]
			.into_iter()
			.filter(|part| !part.is_empty())
			.collect::<Vec<_>>()
			.join(" - ");
		Self {
			title: (!title.is_empty()).then_some(title),
			chapter_number: chapter.index.and_then(|index| match index {
				Index::Number(number) => Some(number),
				Index::Text(text) => text.parse().ok(),
			}),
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
	#[serde(default)]
	pub pages: Vec<ComicPage>,
	pub page_key: Option<String>,
}

#[derive(Deserialize)]
pub struct ReaderChapter {
	pub chapter_content: Option<String>,
}

#[derive(Deserialize)]
pub struct ComicPage {
	pub src: String,
	#[serde(rename = "k")]
	pub token: Option<String>,
}
