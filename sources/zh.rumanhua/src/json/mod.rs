mod decrypt;

pub use decrypt::parse_images_from_html;

use crate::net::post_request;
use aidoku::{
	Result,
	alloc::{String, Vec},
	error,
};
use serde::Deserialize;
use serde_json::Value;

/// `data` is the chapter array, or an empty string when there are no more chapters.
#[derive(Deserialize)]
struct MoreChapters {
	#[serde(default)]
	data: Value,
}

#[derive(Deserialize)]
pub struct ChapterItem {
	pub chapterid: String,
	pub chaptername: String,
}

pub fn get_more_chapters(manga_key: &str) -> Result<Vec<ChapterItem>> {
	let response: MoreChapters =
		post_request("/morechapter", &[("id", manga_key)])?.json_owned()?;
	if !response.data.is_array() {
		return Ok(Vec::new());
	}
	serde_json::from_value(response.data).map_err(|e| error!("Bad chapter list: {e:?}"))
}
