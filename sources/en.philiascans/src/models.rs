use crate::helpers::{BASE_URL, absolute_url, content_rating, status, timestamp, viewer};
use aidoku::{
	Chapter, Manga,
	alloc::{String, Vec},
	prelude::*,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
	slug: String,
	title: String,
	#[serde(alias = "cover_url")]
	cover_image_url: Option<String>,
	latest_chapter_number: Option<String>,
	latest_chapter_at: Option<String>,
	#[serde(default)]
	early_access_count: i32,
}

#[derive(Deserialize)]
pub struct CardList {
	pub items: Vec<Card>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
	title: String,
	synopsis: Option<String>,
	cover_image_url: Option<String>,
	status: String,
	#[serde(rename = "type")]
	kind: String,
	content_rating: String,
	genres: Vec<Name>,
	authors: Vec<Name>,
	artists: Vec<Name>,
}

#[derive(Deserialize)]
struct Name {
	name: String,
}

#[derive(Deserialize)]
pub struct ChapterList {
	pub items: Vec<ChapterItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterItem {
	pub slug: String,
	number: String,
	title: Option<String>,
	published_at: Option<String>,
	effective_coin_price: i32,
	purchased: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
	pub chapter: ReaderChapter,
	pub has_access: bool,
}

#[derive(Deserialize)]
pub struct ReaderChapter {
	pub id: i32,
	#[serde(default)]
	pub pages: Vec<PageData>,
}

#[derive(Deserialize)]
pub struct PageData {
	pub position: i32,
	pub url: String,
}

fn names(values: Vec<Name>) -> Option<Vec<String>> {
	(!values.is_empty()).then(|| values.into_iter().map(|value| value.name).collect())
}

impl From<Card> for Manga {
	fn from(card: Card) -> Self {
		Manga {
			key: card.slug,
			title: card.title,
			cover: card.cover_image_url.map(absolute_url),
			..Default::default()
		}
	}
}

impl Card {
	pub fn latest_chapter(&mut self) -> Option<Chapter> {
		let number = self.latest_chapter_number.take()?;
		Some(Chapter {
			chapter_number: number.parse().ok(),
			key: format!("chapter-{}", number.replace('.', "-")),
			date_uploaded: self.latest_chapter_at.as_deref().and_then(timestamp),
			locked: self.early_access_count > 0,
			..Default::default()
		})
	}
}

impl Series {
	pub fn into_manga(self, key: &str) -> Manga {
		let mut tags = names(self.genres);
		if let Some(tags) = &mut tags {
			tags.sort_unstable();
		}
		Manga {
			key: key.into(),
			title: self.title,
			cover: self.cover_image_url.map(absolute_url),
			authors: names(self.authors),
			artists: names(self.artists),
			// Markdown joins lines that don't end in two spaces
			description: self
				.synopsis
				.filter(|text| !text.is_empty())
				.map(|text| text.replace('\n', "  \n")),
			url: Some(format!("{BASE_URL}/series/{key}")),
			tags,
			status: status(&self.status),
			content_rating: content_rating(&self.content_rating),
			viewer: viewer(&self.kind),
			..Default::default()
		}
	}
}

impl ChapterItem {
	pub fn locked(&self) -> bool {
		self.effective_coin_price > 0 && !self.purchased
	}
}

impl From<ChapterItem> for Chapter {
	fn from(chapter: ChapterItem) -> Self {
		Chapter {
			locked: chapter.locked(),
			key: chapter.slug,
			title: chapter.title.filter(|title| !title.is_empty()),
			chapter_number: chapter.number.parse().ok(),
			date_uploaded: chapter.published_at.as_deref().and_then(timestamp),
			..Default::default()
		}
	}
}

impl PageData {
	pub fn is_encrypted(&self) -> bool {
		self.url.contains("_s.")
	}

	pub fn is_promo(&self) -> bool {
		self.url.contains("/media/promo/")
	}
}
