use aidoku::alloc::{String, Vec};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	#[serde(default)]
	pub success: bool,
	pub message: Option<String>,
	pub data: Option<T>,
}

#[derive(Deserialize)]
pub struct GenreData {
	pub items: Vec<Genre>,
}

#[derive(Deserialize)]
pub struct Genre {
	pub slug: String,
	pub name: String,
}

#[derive(Deserialize)]
pub struct ListData {
	pub items: Vec<TitleListItem>,
	pub pagination: Pagination,
}

#[derive(Deserialize)]
pub struct Pagination {
	#[serde(default)]
	pub has_next: bool,
}

#[derive(Deserialize)]
pub struct TrendingData {
	pub items: Vec<TitleListItem>,
}

#[derive(Deserialize)]
pub struct TitleListItem {
	pub id: String,
	pub name: String,
	pub slug: Option<String>,
	pub cover: Option<String>,
	pub status: Option<String>,
	#[serde(default)]
	pub is_adult: bool,
	#[serde(default)]
	pub genres: Vec<NamedSlug>,
	pub genre_slugs: Option<String>,
}

#[derive(Deserialize)]
pub struct TitleDetailData {
	pub title: TitleDetail,
}

#[derive(Deserialize)]
pub struct TitleDetail {
	pub id: String,
	pub name: String,
	pub slug: Option<String>,
	pub summary: Option<String>,
	pub cover: Option<String>,
	pub status: Option<String>,
	#[serde(default)]
	pub genres: Vec<NamedSlug>,
	#[serde(default)]
	pub authors: Vec<NamedSlug>,
	#[serde(default)]
	pub artists: Vec<NamedSlug>,
	#[serde(default)]
	pub tags: Vec<NamedSlug>,
	#[serde(default)]
	pub is_adult: bool,
}

#[derive(Deserialize)]
pub struct NamedSlug {
	pub name: String,
	pub slug: Option<String>,
}

#[derive(Deserialize)]
pub struct ChapterListData {
	pub chapters: Vec<ChapterListItem>,
}

#[derive(Deserialize)]
pub struct ChapterListItem {
	pub id: String,
	pub name: String,
	pub url: Option<String>,
	pub updated_at: Option<String>,
}

#[derive(Deserialize)]
pub struct ChapterDetailData {
	pub chapter: ChapterDetail,
}

#[derive(Deserialize)]
pub struct ChapterDetail {
	pub content: Option<String>,
}

#[derive(Deserialize)]
pub struct BySlugData {
	pub new_url: String,
}
