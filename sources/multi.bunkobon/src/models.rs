use crate::{
	BASE_URL,
	helpers::{Section, cover_url, display_title, release_day, title_case, volume_title},
};
use aidoku::{
	Chapter, ContentRating, HashMap, Manga, MangaStatus,
	alloc::{String, Vec, string::ToString, vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use core::{
	fmt::{Display, Formatter},
	mem::take,
};
use serde::Deserialize;

// A number, or "489-sh" for some spin-offs
#[derive(Deserialize)]
#[serde(untagged)]
pub enum SeriesId {
	Number(u32),
	Text(String),
}

impl Display for SeriesId {
	fn fmt(&self, f: &mut Formatter) -> core::fmt::Result {
		match self {
			Self::Number(id) => id.fmt(f),
			Self::Text(id) => id.fmt(f),
		}
	}
}

#[derive(Deserialize)]
pub struct CatalogResponse {
	pub items: Vec<CatalogItem>,
	pub total: i32,
}

#[derive(Deserialize)]
pub struct CatalogItem {
	#[serde(rename = "ranobedbId")]
	id: SeriesId,
	lang: String,
	title: String,
	#[serde(default)]
	genres: Vec<String>,
}

impl CatalogItem {
	pub fn into_manga(self, label_editions: bool) -> Manga {
		let Self {
			id,
			lang: category,
			title,
			genres,
		} = self;
		Manga {
			key: format!("{id}/{category}"),
			title: display_title(&title, &category, label_editions),
			cover: Some(cover_url(&id.to_string(), &category)),
			content_rating: content_rating(genres.iter().map(String::as_str)),
			..Default::default()
		}
	}
}

fn content_rating<'a>(labels: impl Iterator<Item = &'a str>) -> ContentRating {
	labels.fold(ContentRating::Unknown, |rating, label| match label {
		"hentai" => ContentRating::NSFW,
		"ecchi" | "mature" if rating != ContentRating::NSFW => ContentRating::Suggestive,
		_ => rating,
	})
}

#[derive(Deserialize)]
pub struct BatchResponse {
	// Null for a series the category doesn't have
	pub series: HashMap<String, Option<BatchSeries>>,
}

#[derive(Deserialize)]
pub struct BatchSeries {
	pub title: String,
}

#[derive(Deserialize)]
pub struct Series {
	id: SeriesId,
	title: String,
	publication_status: Option<String>,
	book_description: Option<Description>,
	#[serde(default)]
	books: Vec<Book>,
	#[serde(default)]
	staff: Vec<Staff>,
	#[serde(default)]
	tags: Vec<Tag>,
}

#[derive(Deserialize)]
struct Description {
	description: Option<String>,
	description_ja: Option<String>,
}

#[derive(Deserialize)]
struct Book {
	id: u32,
	title: String,
	c_release_date: Option<u32>,
	c_release_dates: Option<HashMap<String, u32>>,
}

#[derive(Deserialize)]
struct Staff {
	role_type: String,
	name: String,
	romaji: Option<String>,
}

#[derive(Deserialize)]
struct Tag {
	name: String,
}

impl Series {
	// Titles name the volume, since the app skips unnumbered chapters that share a volume number
	pub fn take_chapters(&mut self, category: &str) -> Vec<Chapter> {
		let language = if category == "jp" { "ja" } else { "en" };
		let sections = Section::all();
		take(&mut self.books)
			.into_iter()
			.flat_map(|book| {
				let id = book.id.to_string();
				let volume = volume_title(&book.title, &self.title);
				let date_uploaded = book
					.c_release_dates
					.and_then(|dates| dates.get(language).copied())
					.or(book.c_release_date)
					.and_then(|date| {
						parse_date_with_options(
							release_day(date),
							"yyyy-MM-dd",
							"en_US_POSIX",
							"UTC",
						)
					});
				sections
					.iter()
					.map(|section| Chapter {
						key: section.key(&id),
						title: Some(section.title(&volume)),
						date_uploaded,
						url: Some(format!("{BASE_URL}/book/{id}/{category}")),
						language: Some(language.into()),
						..Default::default()
					})
					.collect::<Vec<_>>()
			})
			.rev()
			.collect()
	}

	pub fn into_manga(self, category: &str, label_editions: bool) -> Manga {
		let Self {
			id,
			title,
			publication_status,
			book_description,
			staff,
			tags,
			..
		} = self;
		let credits = |role: &str| -> Option<Vec<String>> {
			let mut names: Vec<String> = Vec::new();
			for person in staff.iter().filter(|person| person.role_type == role) {
				let name = match &person.romaji {
					Some(romaji) if category != "jp" => romaji,
					_ => &person.name,
				};
				if !names.contains(name) {
					names.push(name.clone());
				}
			}
			(!names.is_empty()).then_some(names)
		};
		let authors = credits("author");
		let artists = credits("artist");
		// Already Markdown. Some translations only have the Japanese one.
		let description = book_description.and_then(|description| {
			let mut texts = vec![description.description, description.description_ja];
			if category == "jp" {
				texts.reverse();
			}
			texts.into_iter().flatten().find(|text| !text.is_empty())
		});
		let content_rating = content_rating(tags.iter().map(|tag| tag.name.as_str()));
		// A few names are both a genre and a tag
		let mut tags: Vec<String> = tags.into_iter().map(|tag| title_case(&tag.name)).collect();
		tags.sort_unstable();
		tags.dedup();
		let key = format!("{id}/{category}");
		Manga {
			title: display_title(&title, category, label_editions),
			cover: Some(cover_url(&id.to_string(), category)),
			artists,
			authors,
			description,
			url: Some(format!("{BASE_URL}/series/{key}")),
			tags: Some(tags),
			status: match publication_status.as_deref() {
				Some("ongoing") => MangaStatus::Ongoing,
				Some("completed") => MangaStatus::Completed,
				Some("hiatus" | "stalled") => MangaStatus::Hiatus,
				Some("cancelled") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			},
			content_rating,
			key,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct BookDetails {
	pub series: BookSeries,
}

#[derive(Deserialize)]
pub struct BookSeries {
	pub id: SeriesId,
}
