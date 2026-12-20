use aidoku::{
	Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{html::Document, net::Request},
	prelude::*,
};

use serde::{Deserialize, de::DeserializeOwned};

pub const BASE_URL: &str = "https://submanhwa.com";

#[derive(Deserialize)]
pub struct ChapterListDto {
	pub html: String,
	#[serde(rename = "mas")]
	pub has_next: bool,
}

pub struct LibraryParams<'a> {
	pub query: Option<&'a str>,
	pub sort: &'a str,
	pub kind: &'a str,
	pub status: &'a str,
	pub genre: &'a str,
}

impl<'a> LibraryParams<'a> {
	pub fn sorted(sort: &'a str) -> Self {
		Self {
			query: None,
			sort,
			kind: "",
			status: "",
			genre: "",
		}
	}
}

pub fn library_url(params: &LibraryParams, page: i32) -> String {
	let mut qs = QueryParameters::new();
	let mut push = |name: &str, value: &str| {
		if !value.is_empty() {
			qs.push(name, Some(value));
		}
	};
	push("search", params.query.unwrap_or_default());
	push("sort", params.sort);
	push("type", params.kind);
	push("status", params.status);
	push("genre", params.genre);
	if page > 1 {
		qs.push("page", Some(&page.to_string()));
	}

	if qs.is_empty() {
		format!("{BASE_URL}/biblioteca")
	} else {
		format!("{BASE_URL}/biblioteca?{qs}")
	}
}

pub fn fetch_html(url: &str) -> Result<Document> {
	let mut request = Request::get(url)?;
	request.set_header("Referer", &format!("{BASE_URL}/"));
	request.set_header("Origin", BASE_URL);
	Ok(request.html()?)
}

pub fn fetch_json<T: DeserializeOwned>(url: &str) -> Result<T> {
	Request::get(url)?
		.header("X-Requested-With", "XMLHttpRequest")
		.json_owned()
}

pub fn path_segments(url: &str) -> Vec<&str> {
	let url = url.split(['?', '#']).next().unwrap_or_default();
	let path = match url.split_once("://") {
		Some((_, rest)) => rest
			.split_once('/')
			.map(|(_, path)| path)
			.unwrap_or_default(),
		None => url,
	};
	path.split('/').filter(|part| !part.is_empty()).collect()
}

pub fn manga_key(url: &str) -> Option<String> {
	match path_segments(url).as_slice() {
		["serie", slug] => Some((*slug).into()),
		_ => None,
	}
}

pub fn chapter_key(url: &str) -> Option<String> {
	match path_segments(url).as_slice() {
		["serie", _, chapter] => Some((*chapter).into()),
		_ => None,
	}
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/serie/{key}")
}

pub fn chapter_url(manga_key: &str, chapter_key: &str) -> String {
	format!("{BASE_URL}/serie/{manga_key}/{chapter_key}")
}
