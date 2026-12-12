use crate::{models::CardList, settings};
use aidoku::{
	MangaPageResult, Result,
	alloc::{String, Vec, format, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::{Request, Response},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://toonkotsu.com";
pub const CDN_URL: &str = "https://img.toonkotsu.com";

#[derive(Default)]
pub struct BrowseParams {
	pub page: i32,
	pub query: Option<String>,
	pub tags: Vec<String>,
	pub without: Vec<String>,
	pub any_tag: bool,
	pub detailed_tags: Vec<String>,
	pub detailed_without: Vec<String>,
	pub weight: Option<String>,
	pub spoilers: bool,
	pub statuses: Vec<String>,
	pub demographics: Vec<String>,
	pub origins: Vec<String>,
	pub ratings: Vec<String>,
	pub year: Option<String>,
	pub years: (Option<i32>, Option<i32>),
	pub chapters: (Option<i32>, Option<i32>),
	pub score: Option<String>,
	pub updated: Option<String>,
	pub added: Option<String>,
	pub letter: Option<String>,
	pub author: Option<String>,
	pub publisher: Option<String>,
	pub sort: Option<String>,
	pub ascending: bool,
}

impl BrowseParams {
	pub fn new(page: i32) -> Self {
		Self {
			page,
			without: settings::blocked_tags(),
			detailed_without: settings::blocked_detailed_tags(),
			origins: settings::origins(),
			ratings: settings::content_ratings(),
			..Default::default()
		}
	}

	pub fn sorted(page: i32, sort: &str) -> Self {
		Self {
			sort: Some(sort.into()),
			..Self::new(page)
		}
	}

	pub fn matches_nothing(&self) -> bool {
		self.origins.is_empty()
			|| self.ratings.is_empty()
			|| self.creator().is_some_and(|slug| slug.is_empty())
	}

	/// The site finds creators by slug, keeping only letters and digits within each word:
	/// "Man☆Gatarou" is `mangatarou`.
	fn creator(&self) -> Option<String> {
		self.author.as_ref().map(|name| {
			name.split(|c: char| c.is_whitespace() || c == '-')
				.map(|word| {
					word.chars()
						.filter(char::is_ascii_alphanumeric)
						.collect::<String>()
						.to_ascii_lowercase()
				})
				.filter(|word| !word.is_empty())
				.collect::<Vec<_>>()
				.join("-")
		})
	}

	pub fn url(&self) -> String {
		let mut query = QueryParameters::new();
		// Only typed text and tag names need encoding; the rest are ids, numbers and slugs.
		let mut push = |name: &str, value: &str| match value {
			"" => {}
			_ if ["q", "tags", "without", "publisher"].contains(&name) => {
				query.push(name, Some(value))
			}
			_ => query.push_encoded(name, Some(value)),
		};
		push("q", self.query.as_deref().unwrap_or_default());
		let unless_asked = |without: &[String], asked: &[String]| {
			without
				.iter()
				.filter(|tag| !asked.iter().any(|asked| asked.eq_ignore_ascii_case(tag)))
				.map(String::as_str)
				.collect::<Vec<_>>()
				.join(",")
		};
		push("tags", &self.tags.join(","));
		push("without", &unless_asked(&self.without, &self.tags));
		if self.any_tag {
			push("mode", "any");
		}
		push("btags", &self.detailed_tags.join(","));
		push(
			"bwithout",
			&unless_asked(&self.detailed_without, &self.detailed_tags),
		);
		// Weight and spoilers only narrow the detailed tags a search asks for.
		if !self.detailed_tags.is_empty() {
			push("bweight", self.weight.as_deref().unwrap_or_default());
			if self.spoilers {
				push("bspoil", "1");
			}
		}
		push("status", &self.statuses.join(","));
		push("demographic", &self.demographics.join(","));
		if self.origins.len() < 4 {
			push("origin", &self.origins.join(","));
		}
		push("rating", &self.ratings.join(","));
		push("year", self.year.as_deref().unwrap_or_default());
		push("score", self.score.as_deref().unwrap_or_default());
		if self.chapters != (None, None) {
			let bound =
				|value: Option<i32>| value.map(|value| value.to_string()).unwrap_or_default();
			push(
				"ch",
				&format!("{}-{}", bound(self.chapters.0), bound(self.chapters.1)),
			);
		}
		push("updated", self.updated.as_deref().unwrap_or_default());
		push("added", self.added.as_deref().unwrap_or_default());
		if let Some(from) = self.years.0 {
			push("from", &from.to_string());
		}
		if let Some(to) = self.years.1 {
			push("to", &to.to_string());
		}
		push("letter", self.letter.as_deref().unwrap_or_default());
		push("by", &self.creator().unwrap_or_default());
		push("publisher", self.publisher.as_deref().unwrap_or_default());
		push("sort", self.sort.as_deref().unwrap_or_default());
		if self.ascending {
			push("dir", "asc");
		}
		if self.page > 1 {
			push("page", &(self.page - 1).to_string());
		}
		format!("{BASE_URL}/api/browse?{query}")
	}

	pub fn search(&self) -> Result<MangaPageResult> {
		if self.matches_nothing() {
			return Ok(MangaPageResult::default());
		}
		self.page_of(json_request(self.url())?.send()?)
	}

	pub fn page_of(&self, response: Response) -> Result<MangaPageResult> {
		let list: CardList = parse(response)?;
		let blocked = settings::blocked_publishers();
		Ok(MangaPageResult {
			has_next_page: list.pages.is_some_and(|pages| self.page < pages),
			entries: list
				.items
				.into_iter()
				.filter(|card| {
					card.publisher.as_ref().is_none_or(|publisher| {
						self.publisher.as_ref() == Some(publisher) || !blocked.contains(publisher)
					})
				})
				.map(Into::into)
				.collect(),
		})
	}
}

pub fn json_request(url: String) -> Result<Request> {
	Ok(Request::get(url)?
		.header("Accept", "application/json")
		.header("Referer", &format!("{BASE_URL}/")))
}

pub fn ok(response: Response) -> Result<Response> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("Toonkotsu returned status {status}");
	}
	Ok(response)
}

pub fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	ok(response)?.get_json_owned::<T>()
}
