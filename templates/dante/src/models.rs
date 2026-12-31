use crate::helpers::{credits, date, label, novel_title, rating, status};
use aidoku::{
	Chapter, HashMap, Manga, MangaStatus, Viewer,
	alloc::{String, Vec, format},
	helpers::string::PlainText,
};
use serde::Deserialize;

pub type Entry = Series<u32>;
pub type Details = Series<Vec<ChapterItem>>;

// The catalogue counts a series' chapters; the site's pages list them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series<T> {
	pub id: String,
	title: String,
	// Home cards leave the kind out for comics.
	content_kind: Option<String>,
	cover: Option<String>,
	pub r#type: Option<String>,
	pub status: Option<String>,
	description: Option<String>,
	author: Option<String>,
	artist: Option<String>,
	#[serde(default)]
	genres: Vec<String>,
	created_at: Option<String>,
	pub latest_updated_at_timestamp: Option<f64>,
	pub chapters: T,
}

impl<T> Series<T> {
	pub fn is_novel(&self) -> bool {
		self.content_kind.as_deref() == Some("novel")
	}

	pub fn key(&self) -> String {
		let kind = if self.is_novel() { "novel" } else { "manga" };
		format!("/{kind}/{}", self.id)
	}

	pub fn title(&self) -> &str {
		self.title.trim()
	}

	pub fn created(&self) -> Option<i64> {
		self.created_at.as_deref().and_then(date)
	}

	pub fn status(&self) -> MangaStatus {
		self.status.as_deref().map(status).unwrap_or_default()
	}

	fn tags(&self) -> Vec<String> {
		let mut tags: Vec<_> = self.genres.iter().map(|name| label(name)).collect();
		tags.sort_unstable();
		tags.dedup();
		tags
	}

	pub fn has_any_genre(&self, genres: &[String]) -> bool {
		self.genres.iter().any(|name| {
			let name = label(name);
			genres.iter().any(|genre| genre.eq_ignore_ascii_case(&name))
		})
	}

	pub fn card(&self, base_url: &str) -> Manga {
		Manga {
			key: self.key(),
			title: novel_title(self.title(), self.is_novel()),
			cover: self.cover.as_ref().map(|path| format!("{base_url}{path}")),
			status: self.status(),
			content_rating: rating(&self.tags()),
			..Default::default()
		}
	}

	pub fn details(&self, base_url: &str) -> Manga {
		Manga {
			artists: credits(self.artist.as_deref()),
			authors: credits(self.author.as_deref()),
			// Descriptions are Markdown already, except that a single newline is a line break.
			description: self
				.description
				.as_ref()
				.map(|text| text.trim().lines().collect::<Vec<_>>().join("  \n"))
				.filter(|text| !text.is_empty()),
			url: Some(format!("{base_url}{}", self.key())),
			tags: Some(self.tags()),
			viewer: match self.r#type.as_deref() {
				_ if self.is_novel() => Viewer::Unknown,
				Some("Manga") => Viewer::RightToLeft,
				_ => Viewer::Webtoon,
			},
			..self.card(base_url)
		}
	}
}

impl Entry {
	pub fn featured(&self, base_url: &str, score: Option<f64>) -> Manga {
		let mut pills = Vec::new();
		if let Some(score) = score {
			pills.push(format!("★ {score}"));
		}
		pills.extend(self.r#type.as_deref().map(label));
		if self.chapters > 1 {
			pills.push(format!("{} Chapters", self.chapters));
		}
		pills.extend(self.tags());
		Manga {
			// The big scroller shows Markdown as written.
			description: self
				.description
				.as_ref()
				.map(|text| text.trim().replace('*', "")),
			tags: Some(pills),
			..self.details(base_url)
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterItem {
	id: String,
	number: f32,
	title: Option<String>,
	added_at: Option<String>,
	#[serde(default)]
	pub is_locked: bool,
}

impl ChapterItem {
	pub fn chapter(&self, manga_key: &str) -> Chapter {
		let number = self.number;
		Chapter {
			key: if manga_key.starts_with("/novel/") {
				format!("{manga_key}/{number}")
			} else {
				format!("/read/{}", self.id)
			},
			title: self.title.clone().filter(|title| {
				let label = title
					.strip_prefix("Chapter ")
					.or_else(|| title.strip_prefix("Ch."))
					.unwrap_or(title);
				label.trim().parse() != Ok(number)
			}),
			chapter_number: Some(number),
			date_uploaded: self.added_at.as_deref().and_then(date),
			locked: self.is_locked,
			..Default::default()
		}
	}
}

#[derive(Default, Deserialize)]
pub struct Pinned {
	pub pintoons: Vec<String>,
}

#[derive(Default, Deserialize)]
pub struct Bookmarks {
	pub counts: HashMap<String, f64>,
}

#[derive(Default, Deserialize)]
pub struct Ratings {
	pub ratings: Vec<Stat>,
}

#[derive(Default, Deserialize)]
pub struct Sales {
	pub sales: Vec<Stat>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
	pub manga_id: String,
	#[serde(default, alias = "averageRating", alias = "viewCount")]
	pub score: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsPage {
	pub data_details: Details,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderPage {
	pub data_read: Reader,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
	pub pages: Vec<String>,
	#[serde(default)]
	pub is_locked: bool,
}

#[derive(Deserialize)]
pub struct NovelPage {
	pub document: Document,
}

#[derive(Deserialize)]
pub struct Document {
	pub blocks: Vec<Block>,
}

#[derive(Deserialize)]
pub struct Block {
	kind: String,
	#[serde(default)]
	text: String,
	level: Option<usize>,
	#[serde(default)]
	spans: Vec<Span>,
}

#[derive(Deserialize)]
struct Span {
	start: usize,
	end: usize,
	kind: String,
}

impl Block {
	pub fn markdown(&self) -> String {
		let mut output = match self.kind.as_str() {
			"hr" => return "---".into(),
			"heading" => format!("{} ", "#".repeat(self.level.unwrap_or(1))),
			"quote" => "> ".into(),
			_ => String::new(),
		};
		// Spans count UTF-16 units.
		let units: Vec<_> = self.text.encode_utf16().collect();
		let slice = |start, end| {
			units
				.get(start..end)
				.map(String::from_utf16_lossy)
				.unwrap_or_default()
		};
		let mut position = 0;
		for span in &self.spans {
			output.push_str(&slice(position, span.start).escape_markdown());
			let marked = slice(span.start, span.end);
			// Markers only work against the text itself, so spaces stay outside them.
			let text = marked.trim();
			if text.is_empty() {
				output.push_str(&marked);
			} else {
				let marker = match span.kind.as_str() {
					"bold" => "**",
					"italic" => "*",
					_ => "",
				};
				let (before, after) = marked.split_once(text).unwrap_or_default();
				let text = text.escape_markdown();
				output.push_str(&format!("{before}{marker}{text}{marker}{after}"));
			}
			position = span.end;
		}
		output.push_str(&slice(position, units.len()).escape_markdown());
		output
	}
}
