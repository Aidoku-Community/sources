use crate::helpers::{chapter_title, content_rating, description, names, status, tags, viewer};
use aidoku::{
	Chapter, Manga, MangaWithChapter,
	alloc::{String, Vec, string::ToString},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub struct Series {
	title: String,
	slug: String,
	cover: Option<String>,
	status: Option<String>,
	#[serde(rename = "type")]
	series_type: Option<String>,
	#[serde(default)]
	genres: Vec<String>,
	#[serde(default)]
	recent_chapters: Vec<RecentChapter>,
}

#[derive(Deserialize)]
struct RecentChapter {
	id: i64,
	chapter_number: f32,
	#[serde(default)]
	is_locked: bool,
	created_at: Option<String>,
}

#[derive(Deserialize)]
pub struct SeriesDetails {
	title: String,
	slug: String,
	cover: Option<String>,
	description: Option<String>,
	author: Option<String>,
	artist: Option<String>,
	status: Option<String>,
	#[serde(rename = "type")]
	series_type: Option<String>,
	#[serde(default)]
	genres: Vec<String>,
	#[serde(default)]
	pub chapters: Vec<SeriesChapter>,
}

#[derive(Deserialize)]
pub struct SeriesChapter {
	pub id: i64,
	pub chapter_number: f32,
	title: Option<String>,
	#[serde(default)]
	pub is_locked: bool,
	released_at: Option<String>,
	created_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Pages {
	#[serde(default)]
	pub content: Vec<String>,
}

#[derive(Deserialize)]
pub struct Genre {
	pub title: String,
}

#[derive(Deserialize)]
pub struct Pick {
	title: String,
	slug: String,
	cover: Option<String>,
	#[serde(rename = "type")]
	series_type: Option<String>,
	// A list, or a reference to another record in the page.
	#[serde(default)]
	genres: Value,
	synopsis: Option<String>,
}

// Whole seconds come without a fraction.
fn timestamp(date: &str) -> Option<i64> {
	parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
		.or_else(|| parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ssXXX", "en_US_POSIX", "UTC"))
}

impl From<Series> for Manga {
	fn from(series: Series) -> Self {
		let tags = tags(series.series_type.as_deref(), &series.genres);
		Manga {
			key: series.slug,
			title: series.title,
			cover: series.cover,
			status: status(series.status.as_deref()),
			content_rating: content_rating(&tags),
			..Default::default()
		}
	}
}

impl Series {
	pub fn into_latest(mut self, show_locked: bool) -> Option<MangaWithChapter> {
		let chapter = core::mem::take(&mut self.recent_chapters)
			.into_iter()
			.find(|chapter| show_locked || !chapter.is_locked)?;
		Some(MangaWithChapter {
			manga: self.into(),
			chapter: Chapter {
				key: chapter.id.to_string(),
				chapter_number: Some(chapter.chapter_number),
				date_uploaded: chapter.created_at.as_deref().and_then(timestamp),
				locked: chapter.is_locked,
				..Default::default()
			},
		})
	}
}

impl From<SeriesDetails> for Manga {
	fn from(details: SeriesDetails) -> Self {
		Series {
			title: details.title,
			slug: details.slug,
			cover: details.cover,
			status: details.status,
			series_type: details.series_type,
			genres: details.genres,
			recent_chapters: Vec::new(),
		}
		.into()
	}
}

impl SeriesDetails {
	pub fn into_details(self, base_url: &str) -> Manga {
		let tags = tags(self.series_type.as_deref(), &self.genres);
		Manga {
			url: Some(format!("{base_url}/manga/{}", self.slug)),
			key: self.slug,
			title: self.title,
			cover: self.cover,
			authors: self.author.as_deref().and_then(names),
			artists: self.artist.as_deref().and_then(names),
			description: self.description.as_deref().and_then(description),
			status: status(self.status.as_deref()),
			content_rating: content_rating(&tags),
			viewer: viewer(self.series_type.as_deref()),
			tags: (!tags.is_empty()).then_some(tags),
			..Default::default()
		}
	}
}

impl SeriesChapter {
	pub fn into_chapter(self, base_url: &str, slug: &str) -> Chapter {
		Chapter {
			key: self.id.to_string(),
			title: self
				.title
				.as_deref()
				.and_then(|title| chapter_title(title, self.chapter_number)),
			chapter_number: Some(self.chapter_number),
			// An unset release date comes as year one.
			date_uploaded: self
				.released_at
				.as_deref()
				.and_then(timestamp)
				.filter(|date| *date > 0)
				.or_else(|| self.created_at.as_deref().and_then(timestamp)),
			url: Some(format!(
				"{base_url}/manga/{slug}/chapter-{}",
				self.chapter_number
			)),
			locked: self.is_locked,
			..Default::default()
		}
	}
}

impl From<Pick> for Manga {
	fn from(pick: Pick) -> Self {
		let genres: Vec<&str> = pick
			.genres
			.as_array()
			.into_iter()
			.flatten()
			.filter_map(Value::as_str)
			.collect();
		let tags = tags(pick.series_type.as_deref(), &genres);
		Manga {
			key: pick.slug,
			title: pick.title,
			cover: pick.cover,
			description: pick.synopsis.filter(|synopsis| !synopsis.trim().is_empty()),
			content_rating: content_rating(&tags),
			tags: (!tags.is_empty()).then_some(tags),
			..Default::default()
		}
	}
}
