use crate::{chapter_key, chapter_url, manga_key, manga_slug, manga_url};
use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, MangaWithChapter, Viewer,
	alloc::{String, Vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;

const DATE_FORMAT: &str = "yyyy-MM-dd'T'HH:mm:ss.SSSXXX";

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	pub data: T,
	pub pagination: Option<Pagination>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
	pub current_page: i32,
	pub total_pages: i32,
}

impl From<ApiResponse<Vec<SeriesEntry>>> for MangaPageResult {
	fn from(value: ApiResponse<Vec<SeriesEntry>>) -> Self {
		Self {
			entries: value.data.into_iter().map(Manga::from).collect(),
			has_next_page: value
				.pagination
				.is_some_and(|pagination| pagination.current_page < pagination.total_pages),
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeData {
	#[serde(default)]
	pub featured: Vec<SeriesEntry>,
	#[serde(default)]
	pub popular: Vec<SeriesEntry>,
	#[serde(default)]
	pub latest_chapters: Vec<LatestChapter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesEntry {
	pub slug: String,
	pub title: String,
	pub cover_url: Option<String>,
	// only the featured entries carry one
	pub synopsis: Option<String>,
}

impl From<SeriesEntry> for Manga {
	fn from(value: SeriesEntry) -> Self {
		Self {
			key: manga_key(&value.slug),
			url: Some(manga_url(&value.slug)),
			title: value.title,
			cover: value.cover_url,
			description: value.synopsis,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestChapter {
	pub chapter_id: i64,
	pub number: f32,
	pub title: Option<String>,
	pub published_at: Option<String>,
	pub series_slug: String,
	pub series_title: String,
	pub cover_url: Option<String>,
}

impl From<LatestChapter> for MangaWithChapter {
	fn from(value: LatestChapter) -> Self {
		let chapter = ChapterEntry {
			id: value.chapter_id,
			number: value.number,
			title: value.title,
			published_at: value.published_at,
		};
		Self {
			chapter: chapter.into_chapter(&value.series_slug),
			manga: Manga {
				key: manga_key(&value.series_slug),
				title: value.series_title,
				cover: value.cover_url,
				..Default::default()
			},
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesDetails {
	pub title: String,
	pub synopsis: Option<String>,
	pub status: Option<String>,
	#[serde(rename = "type")]
	pub kind: Option<String>,
	pub format: Option<String>,
	pub cover_url: Option<String>,
	#[serde(default)]
	pub authors: Vec<Named>,
	#[serde(default)]
	pub artists: Vec<Named>,
	#[serde(default)]
	pub genres: Vec<Named>,
}

#[derive(Deserialize)]
pub struct Named {
	pub name: String,
}

#[derive(Deserialize)]
pub struct GenreEntry {
	pub name: String,
	pub slug: String,
}

fn names(values: Vec<Named>) -> Vec<String> {
	values.into_iter().map(|value| value.name).collect()
}

impl SeriesDetails {
	pub fn update(self, manga: &mut Manga) {
		let tags = names(self.genres);
		manga.content_rating = if tags
			.iter()
			.any(|tag| matches!(tag.as_str(), "Adult" | "Hentai" | "Mature" | "Smut"))
		{
			ContentRating::NSFW
		} else if tags.iter().any(|tag| tag == "Ecchi") {
			ContentRating::Suggestive
		} else {
			ContentRating::Safe
		};
		manga.status = match self.status.as_deref() {
			Some("ongoing") => MangaStatus::Ongoing,
			Some("completed") => MangaStatus::Completed,
			Some("hiatus") => MangaStatus::Hiatus,
			_ => MangaStatus::Unknown,
		};
		manga.viewer = match (self.kind.as_deref(), self.format.as_deref()) {
			(Some("manhwa" | "manhua"), _) | (_, Some("longstrip" | "webcomic")) => Viewer::Webtoon,
			_ => Viewer::RightToLeft,
		};
		manga.title = self.title;
		manga.cover = self.cover_url;
		manga.description = self.synopsis;
		manga.authors = Some(names(self.authors));
		manga.artists = Some(names(self.artists));
		manga.tags = Some(tags);
		manga.url = Some(manga_url(manga_slug(&manga.key)));
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterEntry {
	pub id: i64,
	pub number: f32,
	pub title: Option<String>,
	pub published_at: Option<String>,
}

impl ChapterEntry {
	pub fn into_chapter(self, slug: &str) -> Chapter {
		// most titles only repeat the number, ex: "Zero Zero One - Chapter 10"
		let suffix = format!("Chapter {}", self.number);
		Chapter {
			key: chapter_key(slug, self.number, self.id),
			title: self.title.filter(|title| !title.ends_with(&suffix)),
			chapter_number: Some(self.number),
			date_uploaded: self
				.published_at
				.and_then(|date| parse_date_with_options(date, DATE_FORMAT, "en_US_POSIX", "UTC")),
			url: Some(chapter_url(slug, self.number)),
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ReaderData {
	pub chapter: ChapterEntry,
	#[serde(default)]
	pub images: Vec<PageImage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageImage {
	pub image_index: i32,
	pub url: String,
}
