use aidoku::alloc::{String, Vec};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Paged<T> {
	pub items: Vec<T>,
	#[serde(default)]
	pub total: u32,
	#[serde(default)]
	pub limit: u32,
	#[serde(default)]
	pub offset: u32,
}

pub type ListResponse = Paged<ListItem>;
pub type ChapterListResponse = Paged<ChapterItem>;

#[derive(Deserialize)]
pub struct ListItem {
	pub slug: String,
	pub title: String,
	pub cover_url: Option<String>,
	pub status: Option<String>,
	#[serde(default)]
	pub is_nsfw: bool,
	pub medium: Option<String>,
	#[serde(rename = "type")]
	pub kind: Option<String>,
}

#[derive(Deserialize)]
pub struct Detail {
	pub slug: String,
	pub title: String,
	pub cover_url: Option<String>,
	pub description: Option<String>,
	pub status: Option<String>,
	#[serde(default)]
	pub is_nsfw: bool,
	#[serde(default)]
	pub authors: Vec<Named>,
	pub reading_mode: Option<String>,
	#[serde(rename = "type")]
	pub kind: Option<String>,
	#[serde(default)]
	pub genres: Vec<Named>,
	#[serde(default)]
	pub tags: Vec<Tag>,
}

#[derive(Deserialize)]
pub struct Named {
	pub name: String,
	pub role: Option<String>,
}

#[derive(Deserialize)]
pub struct Tag {
	pub name: String,
	#[serde(default)]
	pub is_spoiler: bool,
}

#[derive(Deserialize)]
pub struct ChapterItem {
	pub number: f32,
	pub title: Option<String>,
	pub created_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Genre {
	pub slug: String,
	pub name: String,
}

#[derive(Deserialize)]
pub struct ChapterBody {
	pub body: String,
	#[serde(default)]
	pub locked: bool,
}

#[derive(Deserialize)]
pub struct SeriesChapterBody {
	pub pages: Vec<String>,
}
