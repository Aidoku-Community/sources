use crate::helpers::{BASE_URL, chapter_title};
use aidoku::{
	Chapter, ContentRating, Manga, MangaStatus, Viewer,
	alloc::{String, Vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;
use serde_json::Value;

// Numbers from here on order the side stories (1001), specials (2001) and notices (9999)
const FIRST_EXTRA: f32 = 1000.0;

#[derive(Deserialize)]
pub struct PageData {
	pub nodes: Vec<PageNode>,
}

#[derive(Deserialize)]
pub struct PageNode {
	#[serde(default)]
	pub data: Vec<Value>,
}

#[derive(Deserialize)]
pub struct ComicList {
	pub items: Vec<Comic>,
	pub total: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comic {
	slug: String,
	title: String,
	cover: Option<String>,
	#[serde(rename = "type")]
	kind: String,
	status: String,
	author: Option<String>,
	artist: Option<String>,
	blurb: Option<String>,
	chapter_label: String,
	#[serde(default)]
	chapter_count: i32,
	rating: f32,
	genres: Vec<String>,
	tags: Vec<String>,
	pub chapters: Vec<ChapterItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterItem {
	slug: String,
	number: f32,
	title: Option<String>,
	pub is_premium: bool,
	published_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Reader {
	pub pages: Vec<ReaderPage>,
}

#[derive(Deserialize)]
pub struct ReaderPage {
	pub url: String,
}

fn credits(names: Option<String>) -> Option<Vec<String>> {
	let mut credits: Vec<String> = Vec::new();
	for name in names?.split([',', '/']).map(str::trim) {
		if !name.is_empty() && !credits.iter().any(|known| known == name) {
			credits.push(name.into());
		}
	}
	(!credits.is_empty()).then_some(credits)
}

impl From<Comic> for Manga {
	fn from(comic: Comic) -> Self {
		Manga {
			key: comic.slug,
			title: comic.title,
			cover: comic.cover,
			..Default::default()
		}
	}
}

impl Comic {
	pub fn into_details(mut self) -> Manga {
		let mut tags = core::mem::take(&mut self.genres);
		tags.append(&mut self.tags);
		tags.sort_unstable();
		tags.dedup();
		// The site marks every series safe, so the genres decide
		let tagged = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
		let content_rating = if tagged(&["Adult", "Smut"]) {
			ContentRating::NSFW
		} else if tagged(&["Mature"]) {
			ContentRating::Suggestive
		} else {
			ContentRating::Unknown
		};
		Manga {
			authors: credits(self.author.take()),
			artists: credits(self.artist.take()),
			description: self.blurb.take(),
			url: Some(format!("{BASE_URL}/series/{}", self.slug)),
			status: match self.status.as_str() {
				"Ongoing" => MangaStatus::Ongoing,
				"Completed" => MangaStatus::Completed,
				"Hiatus" => MangaStatus::Hiatus,
				_ => MangaStatus::Unknown,
			},
			content_rating,
			viewer: if self.kind == "Manga" {
				Viewer::RightToLeft
			} else {
				Viewer::Webtoon
			},
			tags: Some(tags),
			..self.into()
		}
	}

	pub fn into_featured(mut self) -> Manga {
		let mut tags = Vec::new();
		if self.rating > 0.0 {
			tags.push(format!("★ {}", self.rating));
		}
		tags.push(self.kind.clone());
		tags.push(core::mem::take(&mut self.chapter_label));
		if self.chapter_count > 1 {
			tags.push(format!("{} Chapters", self.chapter_count));
		}
		tags.extend_from_slice(&self.genres);
		Manga {
			tags: Some(tags),
			..self.into_details()
		}
	}
}

impl From<ChapterItem> for Chapter {
	fn from(chapter: ChapterItem) -> Self {
		let extra = chapter.number > FIRST_EXTRA;
		Chapter {
			title: if extra {
				chapter.title
			} else {
				chapter
					.title
					.and_then(|title| chapter_title(&title, chapter.number).map(Into::into))
			},
			chapter_number: (!extra).then_some(chapter.number),
			date_uploaded: chapter.published_at.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			url: Some(format!("{BASE_URL}/series-read/{}", chapter.slug)),
			key: chapter.slug,
			locked: chapter.is_premium,
			..Default::default()
		}
	}
}
