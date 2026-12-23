use crate::{
	models::{ApiResponse, Detail, Reader, Title},
	settings,
};
use aidoku::{
	Manga, MangaPageResult, Result,
	alloc::{String, Vec, format, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::Request,
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://baetoon.com";
const PAGE_SIZE: &str = "24";

pub const SORTS: [&str; 5] = [
	"recent-add",
	"lastest-updates",
	"most-view",
	"top-rates",
	"a-z",
];

pub enum Path<'a> {
	Series(&'a str),
	Chapter(&'a str),
}

pub fn parse_path(url: &str) -> Option<Path<'_>> {
	let path = url.strip_prefix(BASE_URL)?.split(['?', '#']).next()?;
	let path = path.trim_end_matches('/');
	if let Some(key) = path.strip_prefix("/title-detail/") {
		(!key.is_empty() && !key.contains('/')).then_some(Path::Series(key))
	} else {
		let id = path.strip_prefix("/chapter-detail/")?;
		(!id.is_empty() && !id.contains('/')).then_some(Path::Chapter(id))
	}
}

pub struct Exclusions {
	pub tags: Vec<String>,
	pub authors: Vec<String>,
}

impl Exclusions {
	pub fn new() -> Self {
		Self {
			tags: settings::excluded_tags(),
			authors: settings::excluded_authors(),
		}
	}

	pub fn allows(&self, title: &Title) -> bool {
		!title.has_any_tag(&self.tags) && !title.by_any_author(&self.authors)
	}
}

pub struct SearchParams {
	pub query: Option<String>,
	pub sort: &'static str,
	pub tag: Option<String>,
	pub author: Option<String>,
	pub keywords: Option<String>,
	pub exclusions: Exclusions,
}

impl SearchParams {
	pub fn new(query: Option<String>) -> Self {
		Self {
			query,
			sort: SORTS[0],
			tag: None,
			author: None,
			keywords: None,
			exclusions: Exclusions::new(),
		}
	}

	pub fn sorted(sort: &'static str) -> Self {
		Self {
			sort,
			..Self::new(None)
		}
	}

	pub fn url(&self, page: i32) -> String {
		let mut query = QueryParameters::new();
		if self.query.is_some() {
			query.push("text", self.query.as_deref());
		}
		for (name, value) in [
			("tag", self.tag.as_deref()),
			("author", self.author.as_deref()),
			("keywords", self.keywords.as_deref()),
		] {
			if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
				query.push(name, Some(value));
			}
		}
		query.push_encoded("sort", Some(self.sort));
		query.push_encoded("page", Some(&page.to_string()));
		query.push_encoded("limit", Some(PAGE_SIZE));
		format!("{BASE_URL}/api/titles/search?{query}")
	}

	pub fn page(&self, page: i32) -> Result<MangaPageResult> {
		let response: ApiResponse<Vec<Title>> = get(&self.url(page))?;
		let asked_author = self
			.author
			.as_deref()
			.map(|name| name.trim().to_lowercase())
			.filter(|name| !name.is_empty());
		Ok(MangaPageResult {
			entries: response
				.data
				.into_iter()
				.filter(|title| {
					!title.has_any_tag(&self.exclusions.tags)
						&& (self.exclusions.authors.is_empty()
							|| asked_author
								.as_deref()
								.is_some_and(|asked| title.has_author(asked))
							|| !title.by_any_author(&self.exclusions.authors))
				})
				.filter_map(|title| Manga::try_from(title).ok())
				.collect(),
			has_next_page: response
				.pagination
				.is_some_and(|pagination| pagination.page < pagination.total_pages),
		})
	}
}

pub fn detail(key: &str) -> Result<Detail> {
	Ok(get::<ApiResponse<Detail>>(&format!("{BASE_URL}/api/titles/{key}"))?.data)
}

pub fn reader(id: &str) -> Result<Reader> {
	let reader = get::<ApiResponse<Reader>>(&format!("{BASE_URL}/api/chapters/{id}"))?.data;
	if reader.id != id {
		bail!("BaeToon opened another chapter in place of this one");
	}
	Ok(reader)
}

pub fn get<T: DeserializeOwned>(url: &str) -> Result<T> {
	let response = Request::get(url)?
		.header("Accept", "application/json")
		.header("Referer", &format!("{BASE_URL}/"))
		.send()?;
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("BaeToon returned status {status}");
	}
	response.get_json_owned()
}
