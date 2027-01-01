use crate::{
	helpers::chapter_url,
	models::{GraphQLResponse, SearchData, SearchResults},
	settings,
};
use aidoku::{
	MangaPageResult, Result,
	alloc::{String, Vec, string::ToString},
	imports::net::Request,
	prelude::*,
};
use serde::de::DeserializeOwned;
use serde_json::json;

pub const BASE_URL: &str = "https://mangahub.io";
const PAGE_SIZE: i32 = 30;

// Sort indices must match filters.json
pub const SORTS: [&str; 5] = ["POPULAR", "LATEST", "ALPHABET", "NEW", "COMPLETED"];

// The genres the site only lists with its NSFW and yaoi switches on
const NSFW_GENRES: [&str; 4] = ["erotica", "hentai", "pornographic", "r-18"];
const YAOI_GENRES: [&str; 2] = ["boys-love", "yaoi"];

pub fn fetch<T: DeserializeOwned>(query: &str, access_key: Option<&str>) -> Result<T> {
	let mut request = Request::post(format!("{BASE_URL}/graphql"))?
		.header("Accept", "application/json")
		.header("Content-Type", "application/json")
		.header("Origin", BASE_URL)
		.header("Referer", &format!("{BASE_URL}/"))
		.body(json!({ "query": query }).to_string());
	if let Some(key) = access_key {
		request.set_header("x-mhub-access", key);
	}
	let response: GraphQLResponse<T> = request.json_owned()?;
	if let Some(error) = response.errors.unwrap_or_default().first() {
		bail!("MangaHub: {}", error.message);
	}
	response.data.ok_or(error!("MangaHub returned no data"))
}

pub fn access_key(manga_key: &str, chapter_key: &str) -> Result<Option<String>> {
	let response = Request::get(format!(
		"{}?reloadKey=1",
		chapter_url(manga_key, chapter_key)
	))?
	.header("Accept", "text/html")
	.header("Referer", &format!("{BASE_URL}/"))
	.send()?;
	Ok(response.get_header("Set-Cookie").and_then(|cookies| {
		let (_, key) = cookies.split_once("mhub_access=")?;
		key.split(';').next().map(Into::into)
	}))
}

pub fn hide_arguments(genres: &[String]) -> String {
	let searches = |ids: &[&str]| genres.iter().any(|genre| ids.contains(&genre.as_str()));
	format!(
		"hideNSFW:{},hideYaoi:{}",
		!settings::show_nsfw() && !searches(&NSFW_GENRES),
		!settings::show_yaoi() && !searches(&YAOI_GENRES)
	)
}

pub struct SearchParams {
	pub query: String,
	pub sort: &'static str,
	pub genres: Vec<String>,
	pub genre_mode: String,
	pub excluded_genres: Vec<String>,
}

impl Default for SearchParams {
	fn default() -> Self {
		Self {
			query: String::new(),
			sort: SORTS[0],
			genres: Vec::new(),
			genre_mode: "OR".into(),
			excluded_genres: settings::excluded_genres(),
		}
	}
}

impl SearchParams {
	pub fn field(&self, page: i32, alternative_titles: bool) -> String {
		let genres = if self.genres.is_empty() {
			"all".into()
		} else {
			self.genres.join(",")
		};
		let alt = if alternative_titles { ",alt:true" } else { "" };
		format!(
			"search(x:m01,q:{}{alt},genre:{},genreMode:{},excludeGenre:{},mod:{},{},count:true,offset:{}){{rows{{slug,title,image}},count}}",
			json!(self.query),
			json!(genres),
			self.genre_mode,
			json!(self.excluded_genres.join(",")),
			self.sort,
			hide_arguments(&self.genres),
			(page - 1) * PAGE_SIZE,
		)
	}

	fn results(&self, page: i32, alternative_titles: bool) -> Result<SearchResults> {
		let query = format!("{{{}}}", self.field(page, alternative_titles));
		Ok(fetch::<SearchData>(&query, None)?.search)
	}

	pub fn page(&self, page: i32) -> Result<MangaPageResult> {
		let mut results = self.results(page, false)?;
		if results.rows.is_empty() && !self.query.is_empty() {
			results = self.results(page, true)?;
		}
		Ok(MangaPageResult {
			has_next_page: page * PAGE_SIZE < results.count,
			entries: results
				.rows
				.into_iter()
				.filter_map(|item| item.try_into().ok())
				.collect(),
		})
	}
}
