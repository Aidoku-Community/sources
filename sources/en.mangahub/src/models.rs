use crate::{
	api::BASE_URL,
	helpers::{content_rating, split_list, status, viewer, volume_and_title},
};
use aidoku::{
	AidokuError, Chapter, Manga, Result,
	alloc::{String, Vec, string::ToString},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;

const COVER_URL: &str = "https://thumb.mghcdn.com";

#[derive(Deserialize)]
pub struct GraphQLResponse<T> {
	pub data: Option<T>,
	pub errors: Option<Vec<GraphQLError>>,
}

#[derive(Deserialize)]
pub struct GraphQLError {
	pub message: String,
}

#[derive(Deserialize)]
pub struct SearchData {
	pub search: SearchResults,
}

#[derive(Deserialize)]
pub struct SearchResults {
	pub rows: Vec<MangaItem>,
	pub count: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeData {
	pub latest_popular: Vec<MangaItem>,
	pub latest: Vec<MangaItem>,
	pub new: SearchResults,
	pub popular: SearchResults,
}

#[derive(Deserialize)]
pub struct MangaData {
	pub manga: Option<MangaItem>,
}

#[derive(Deserialize)]
pub struct ChapterData {
	pub chapter: Option<ChapterPages>,
}

#[derive(Deserialize)]
pub struct ChapterPages {
	pub pages: String,
}

#[derive(Deserialize)]
pub struct PageNames {
	#[serde(rename = "p")]
	pub prefix: String,
	#[serde(rename = "i")]
	pub names: Vec<String>,
}

#[derive(Deserialize)]
pub struct MangaItem {
	slug: Option<String>,
	title: Option<String>,
	image: Option<String>,
	status: Option<String>,
	author: Option<String>,
	artist: Option<String>,
	pub genres: Option<String>,
	description: Option<String>,
	pub chapters: Option<Vec<ChapterItem>>,
}

#[derive(Deserialize)]
pub struct ChapterItem {
	pub number: f32,
	title: Option<String>,
	date: Option<String>,
}

impl TryFrom<MangaItem> for Manga {
	type Error = AidokuError;

	fn try_from(item: MangaItem) -> Result<Self> {
		let (Some(key), Some(title)) = (item.slug, item.title) else {
			bail!("MangaHub sent a series without a name");
		};
		Ok(Manga {
			key,
			title,
			cover: item.image.map(|image| format!("{COVER_URL}/{image}")),
			..Default::default()
		})
	}
}

impl MangaItem {
	pub fn into_details(mut self) -> Result<Manga> {
		let mut genres = split_list(self.genres.as_deref(), ',').unwrap_or_default();
		genres.sort_unstable();
		Ok(Manga {
			authors: split_list(self.author.as_deref(), ';'),
			artists: split_list(self.artist.as_deref(), ';'),
			description: self
				.description
				.take()
				.filter(|text| !text.trim().is_empty()),
			url: self
				.slug
				.as_ref()
				.map(|slug| format!("{BASE_URL}/manga/{slug}")),
			status: status(self.status.as_deref()),
			content_rating: content_rating(&genres),
			viewer: viewer(&genres),
			tags: Some(genres),
			..self.try_into()?
		})
	}
}

impl From<ChapterItem> for Chapter {
	fn from(item: ChapterItem) -> Self {
		let (volume_number, title) =
			volume_and_title(item.title.as_deref().unwrap_or_default(), item.number);
		Chapter {
			key: item.number.to_string(),
			title,
			volume_number,
			chapter_number: Some(item.number),
			date_uploaded: item.date.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			..Default::default()
		}
	}
}
