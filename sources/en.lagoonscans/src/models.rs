use crate::{BASE_URL, helpers::search_text};
use aidoku::{
	Manga,
	alloc::{String, Vec, string::ToString},
	prelude::*,
	serde::Deserialize,
};
use serde_json::Value;

/// Rows are plain arrays, read by position.
#[derive(Deserialize)]
pub struct Catalogue {
	genres: Vec<Value>,
	series: Vec<Value>,
}

pub struct Series {
	pub title: String,
	pub names: String,
	pub key: String,
	pub cover: Option<String>,
	pub genres: Vec<String>,
	pub rating: f64,
	pub chapters: i64,
	pub status: String,
	pub kind: String,
	pub added_at: i64,
}

impl Catalogue {
	pub fn into_series(self) -> Vec<Series> {
		self.series
			.iter()
			.filter_map(|row| {
				let title = row[1].as_str()?;
				Some(Series {
					title: title.into(),
					names: search_text(&format!("{title} {}", row[2].as_str().unwrap_or_default())),
					key: row[5].as_str()?.strip_prefix(BASE_URL)?.into(),
					cover: row[8].as_str().map(Into::into),
					// A series names its genres by their place in the genre list.
					genres: row[7]
						.as_array()?
						.iter()
						.filter_map(|index| {
							let genre = self.genres.get(index.as_u64()? as usize)?;
							Some(genre[3].as_i64()?.to_string())
						})
						.collect(),
					rating: row[9].as_f64().unwrap_or_default(),
					chapters: row[10].as_i64().unwrap_or_default(),
					status: row[11].as_str().unwrap_or_default().into(),
					kind: row[12].as_str().unwrap_or_default().into(),
					added_at: row[13].as_i64().unwrap_or_default(),
				})
			})
			.collect()
	}
}

impl From<Series> for Manga {
	fn from(series: Series) -> Self {
		Self {
			key: series.key,
			title: series.title,
			cover: series.cover,
			..Default::default()
		}
	}
}
