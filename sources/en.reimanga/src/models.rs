use crate::helpers::{BASE_URL, chapter_title, compact_count, content_rating};
use aidoku::{
	Chapter, Manga, MangaStatus, MangaWithChapter, Viewer,
	alloc::{String, Vec, string::ToString},
	imports::std::parse_date_with_options,
	prelude::*,
};
use core::mem;
use serde::{Deserialize, Deserializer, de::IgnoredAny};

#[derive(Deserialize)]
pub struct SeriesPage {
	pub data: Vec<Series>,
	pub pagination: Pagination,
}

#[derive(Deserialize)]
pub struct Pagination {
	#[serde(rename = "totalPages")]
	pub total_pages: i32,
}

// The home and browse feeds name fewer fields than the series endpoint.
#[derive(Deserialize)]
pub struct Series {
	id: i64,
	title: String,
	name_url: String,
	#[serde(default)]
	is_adult: i32,
	completed: Option<i32>,
	#[serde(default, deserialize_with = "score")]
	rating: f32,
	#[serde(default)]
	view_count: u32,
	description: Option<String>,
	#[serde(default)]
	genres: Vec<Name>,
	#[serde(default)]
	tags: Vec<Name>,
	#[serde(default)]
	authors: Vec<Name>,
	chapter_number: Option<String>,
	chapter_title: Option<String>,
	release_date: Option<String>,
}

#[derive(Deserialize)]
pub struct SeriesDetails {
	pub manga: Series,
}

// The trending feed sends genre names, the series endpoint sends objects.
#[derive(Deserialize)]
#[serde(untagged)]
enum Name {
	Text(String),
	Object { name: String },
}

impl From<Name> for String {
	fn from(name: Name) -> Self {
		match name {
			Name::Text(name) | Name::Object { name } => name,
		}
	}
}

#[derive(Deserialize)]
pub struct ChapterItem {
	id: i64,
	name: String,
	chapter_number: String,
	created_at: String,
}

// Only the latest updates quote the score.
fn score<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
	#[derive(Deserialize)]
	#[serde(untagged)]
	enum Score {
		Number(f32),
		Text(String),
		Missing(IgnoredAny),
	}
	Ok(match Score::deserialize(deserializer)? {
		Score::Number(score) => score,
		Score::Text(score) => score.parse().unwrap_or_default(),
		Score::Missing(_) => 0.0,
	})
}

fn parse_date(date: &str) -> Option<i64> {
	parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
}

impl From<Series> for Manga {
	fn from(series: Series) -> Self {
		Manga {
			key: format!("{}-{}", series.name_url, series.id),
			title: series.title,
			cover: Some(format!("{BASE_URL}/covers/{}/thumbnail.webp", series.id)),
			..Default::default()
		}
	}
}

impl Series {
	pub fn into_details(mut self) -> Manga {
		let mut tags: Vec<String> = mem::take(&mut self.genres)
			.into_iter()
			.chain(mem::take(&mut self.tags))
			.map(Into::into)
			.collect();
		tags.sort_unstable();
		tags.dedup();
		let mut authors: Vec<String> = Vec::new();
		for name in mem::take(&mut self.authors).into_iter().map(String::from) {
			if !name.is_empty() && !authors.contains(&name) {
				authors.push(name);
			}
		}
		Manga {
			authors: (!authors.is_empty()).then_some(authors),
			// Markdown joins lines that don't end in two spaces
			description: self
				.description
				.take()
				.map(|text| text.trim().replace('\n', "  \n"))
				.filter(|text| !text.is_empty()),
			url: Some(format!("{BASE_URL}/manga/{}-{}", self.name_url, self.id)),
			status: match self.completed {
				Some(0) => MangaStatus::Ongoing,
				Some(_) => MangaStatus::Completed,
				None => MangaStatus::Unknown,
			},
			content_rating: content_rating(self.is_adult == 1, &tags),
			viewer: if tags
				.iter()
				.any(|tag| ["Long Strip", "Manhua", "Manhwa"].contains(&tag.as_str()))
			{
				Viewer::Webtoon
			} else {
				Viewer::Unknown
			},
			tags: Some(tags),
			..self.into()
		}
	}

	pub fn into_featured(self) -> Manga {
		let mut pills = Vec::new();
		if self.rating > 0.0 {
			pills.push(format!("★ {:.1}", self.rating));
		}
		if self.view_count > 0 {
			pills.push(format!("{} Views", compact_count(self.view_count)));
		}
		let mut manga = self.into_details();
		pills.extend(manga.tags.take().into_iter().flatten());
		manga.tags = Some(pills);
		manga
	}

	pub fn into_update(mut self) -> Option<MangaWithChapter> {
		let number = self.chapter_number.take()?;
		let chapter_number = number.parse().ok();
		Some(MangaWithChapter {
			chapter: Chapter {
				title: self
					.chapter_title
					.take()
					.and_then(|name| chapter_title(&name, chapter_number)),
				chapter_number,
				date_uploaded: self.release_date.take().and_then(|date| parse_date(&date)),
				// This feed has no chapter ids, and the app opens the series from these rows.
				key: number,
				..Default::default()
			},
			manga: self.into(),
		})
	}
}

impl From<ChapterItem> for Chapter {
	fn from(chapter: ChapterItem) -> Self {
		let chapter_number = chapter.chapter_number.parse().ok();
		Chapter {
			key: chapter.id.to_string(),
			title: chapter_title(&chapter.name, chapter_number),
			chapter_number,
			date_uploaded: parse_date(&chapter.created_at),
			..Default::default()
		}
	}
}
