use aidoku::{
	alloc::{String, Vec},
	serde::Deserialize,
};

#[derive(Deserialize)]
pub struct SeriesId {
	pub id: i32,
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
