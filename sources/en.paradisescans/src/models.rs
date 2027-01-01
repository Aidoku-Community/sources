use crate::helpers::{BASE_URL, absolute_url, chapter_title, content_rating, title_case};
use aidoku::{
	Chapter, Manga, MangaStatus, Viewer,
	alloc::{String, Vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct SeriesPage {
	pub data: Vec<Series>,
	pub meta: Meta,
}

#[derive(Deserialize)]
pub struct Meta {
	pub last_page: i32,
}

#[derive(Clone, Deserialize)]
pub struct Series {
	pub slug: String,
	title: String,
	cover_url: Option<String>,
	description: Option<String>,
	author: Option<String>,
	artist: Option<String>,
	#[serde(rename = "type")]
	kind: String,
	status: String,
	genres: Option<Vec<String>>,
	tropes: Option<Vec<String>>,
	age_rating: Option<String>,
	#[serde(default)]
	rating: f32,
	#[serde(default)]
	free_chapters_count: i32,
	pub latest_chapter: Option<ChapterItem>,
}

#[derive(Clone, Deserialize)]
pub struct ChapterItem {
	pub id: String,
	pub number: f32,
	title: Option<String>,
	price: i32,
	#[serde(default)]
	early_access: bool,
	#[serde(default)]
	early_locked: bool,
	created_at: String,
}

#[derive(Deserialize)]
pub struct ReaderChapter {
	#[serde(default)]
	pub images: Vec<String>,
	pub content: Option<String>,
	#[serde(default)]
	pub locked: bool,
}

fn credits(names: Option<String>) -> Option<Vec<String>> {
	let mut credits: Vec<String> = Vec::new();
	for name in names?.split(',').map(str::trim) {
		if !name.is_empty() && !credits.iter().any(|known| known == name) {
			credits.push(name.into());
		}
	}
	(!credits.is_empty()).then_some(credits)
}

impl From<Series> for Manga {
	fn from(series: Series) -> Self {
		Manga {
			key: series.slug,
			title: series.title,
			cover: series.cover_url.map(absolute_url),
			..Default::default()
		}
	}
}

impl Series {
	pub fn into_details(mut self) -> Manga {
		let mut tags: Vec<String> = [self.genres.take(), self.tropes.take()]
			.into_iter()
			.flatten()
			.flatten()
			.map(|name| title_case(&name))
			.collect();
		tags.sort_unstable();
		tags.dedup();
		Manga {
			authors: credits(self.author.take()),
			artists: credits(self.artist.take()),
			// Some descriptions carry an apostrophe entity that lost its `#`. Markdown joins lines
			// that don't end in two spaces.
			description: self
				.description
				.take()
				.map(|text| text.trim().replace("&039;", "'").replace('\n', "  \n"))
				.filter(|text| !text.is_empty()),
			url: Some(format!("{BASE_URL}/series/{}", self.slug)),
			status: match self.status.as_str() {
				"ongoing" => MangaStatus::Ongoing,
				"completed" => MangaStatus::Completed,
				"hiatus" => MangaStatus::Hiatus,
				_ => MangaStatus::Unknown,
			},
			content_rating: content_rating(self.age_rating.as_deref(), &tags),
			viewer: if self.kind == "novel" {
				Viewer::Unknown
			} else {
				Viewer::Webtoon
			},
			tags: Some(tags),
			..self.into()
		}
	}

	// The featured card shows its tropes, then genres, three in all
	pub fn into_featured(self) -> Manga {
		let mut tags = Vec::new();
		if self.rating > 0.0 {
			tags.push(format!("★ {}", self.rating));
		}
		if let Some(chapter) = &self.latest_chapter {
			tags.push(format!("Chapter {}", chapter.number));
		}
		match self.free_chapters_count {
			0 => {}
			1 => tags.push("1 Free Chapter".into()),
			count => tags.push(format!("{count} Free Chapters")),
		}
		for name in self.tropes.iter().chain(&self.genres).flatten() {
			let name = title_case(name);
			if tags.len() < 6 && !tags.contains(&name) {
				tags.push(name);
			}
		}
		Manga {
			tags: Some(tags),
			..self.into_details()
		}
	}
}

impl From<ChapterItem> for Chapter {
	fn from(chapter: ChapterItem) -> Self {
		Chapter {
			title: chapter
				.title
				.and_then(|title| chapter_title(&title, chapter.number)),
			key: chapter.id,
			chapter_number: Some(chapter.number),
			date_uploaded: parse_date_with_options(
				&chapter.created_at,
				"yyyy-MM-dd'T'HH:mm:ss.SSSSSSXXX",
				"en_US_POSIX",
				"UTC",
			),
			locked: chapter.price > 0 || chapter.early_access || chapter.early_locked,
			..Default::default()
		}
	}
}
