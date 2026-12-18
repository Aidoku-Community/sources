use crate::BASE_URL;
use aidoku::{
	Chapter, Manga, Page, PageContent,
	alloc::{String, Vec, format, string::ToString, vec},
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	pub data: Vec<T>,
	pub meta: Option<ApiMeta>,
}

#[derive(Deserialize)]
pub struct ApiMeta {
	pub has_more: bool,
}

#[derive(Deserialize)]
pub struct ApiManga {
	pub id: String,
	pub slug: Option<String>,
	pub title: String,
	pub poster: Option<ApiPoster>,
	pub latest_chapter: Option<f32>,
}

impl From<ApiManga> for Manga {
	fn from(value: ApiManga) -> Self {
		Manga {
			key: value.id,
			title: value.title,
			cover: value
				.poster
				.and_then(|poster| poster.large.or(poster.medium).or(poster.small)),
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ApiPoster {
	pub small: Option<String>,
	pub medium: Option<String>,
	pub large: Option<String>,
}

#[derive(Deserialize)]
pub struct ApiDetailsResponse {
	pub data: ApiMangaDetails,
}

#[derive(Deserialize)]
pub struct ApiMangaDetails {
	// pub hid: String,
	// pub slug: Option<String>,
	pub title: String,
	#[serde(rename = "type")]
	pub manga_type: Option<String>,
	pub status: Option<String>,
	pub content_rating: Option<String>,
	pub poster: Option<ApiPoster>,
	pub synopsis_html: Option<String>,
	pub authors: Option<Vec<ApiEntity>>,
	pub artists: Option<Vec<ApiEntity>>,
	pub genres: Option<Vec<ApiEntity>>,
	pub themes: Option<Vec<ApiEntity>>,
}

#[derive(Deserialize)]
pub struct ApiEntity {
	pub name: String,
}

#[derive(Deserialize)]
pub struct ApiChapter {
	pub id: String,
	pub number: f32,
	pub name: Option<String>,
	pub r#type: Option<String>,
	pub created_at: Option<i64>,
}

impl ApiChapter {
	pub fn into_chapter(self, manga_key: &str, lang: &str) -> Chapter {
		Chapter {
			url: Some(format!("{BASE_URL}/title/{manga_key}/chapter/{}", self.id)),
			key: self.id,
			title: self.name.filter(|name| !name.is_empty()),
			chapter_number: Some(self.number),
			date_uploaded: self.created_at,
			scanlators: if self.r#type.as_deref() == Some("official") {
				Some(vec!["Official".into()])
			} else {
				None
			},
			language: Some(lang.to_string()),
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ApiPagesResponse {
	pub data: ApiChapterPages,
}

#[derive(Deserialize)]
pub struct ApiChapterPages {
	pub pages: ApiPageList,
}

#[derive(Deserialize)]
pub struct ApiPageList {
	pub items: Vec<ApiPage>,
}

#[derive(Deserialize)]
pub struct ApiPage {
	pub url: String,
}

impl From<ApiPage> for Page {
	fn from(value: ApiPage) -> Self {
		Page {
			content: PageContent::url(value.url),
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct ApiTagsResponse {
	pub data: Vec<ApiTag>,
}

#[derive(Deserialize)]
pub struct ApiTag {
	pub id: i32,
	pub name: String,
	#[serde(rename = "type")]
	pub tag_type: String,
}
