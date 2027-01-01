use crate::{models::Card, rsc::extract};
use aidoku::{
	ContentRating, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{
		net::{Request, Response},
		std::parse_date_with_options,
	},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://philiascans.org";

fn checked(response: Response) -> Result<Response> {
	match response.status_code() {
		200..300 => Ok(response),
		404 => bail!("This is no longer on Philia Scans"),
		status => bail!("Philia Scans answered with HTTP {status}"),
	}
}

pub fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	checked(response)?.get_json_owned()
}

pub fn api_request(path: &str) -> Result<Request> {
	Ok(Request::get(format!("{BASE_URL}/api/{path}"))?.header("Accept", "application/json"))
}

pub fn fetch<T: DeserializeOwned>(path: &str) -> Result<T> {
	parse(api_request(path)?.send()?)
}

pub fn image_request(url: &str) -> Result<Request> {
	Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
}

// With the header, a page answers with only its data. The catalogue wants the cookie its own
// script sets before it filters by more than one genre.
pub fn page_request(path: &str) -> Result<Request> {
	Ok(Request::get(format!("{BASE_URL}{path}"))?
		.header("RSC", "1")
		.header("Cookie", "philia_catalog_pass=1"))
}

pub fn flight(response: Response) -> Result<String> {
	checked(response)?.get_string()
}

pub fn cards(flight: &str, property: &str) -> Result<Vec<Card>> {
	extract(flight, property).ok_or_else(|| error!("Philia Scans sent no series list"))
}

pub fn browse_page(mut qs: QueryParameters, page: i32) -> Result<MangaPageResult> {
	// The site redirects its first page to the address without a number
	if page > 1 {
		qs.push_encoded("page", Some(&page.to_string()));
	}
	let flight = flight(page_request(&format!("/all-mangas?{qs}"))?.send()?)?;
	Ok(MangaPageResult {
		has_next_page: extract::<i32>(&flight, r#""totalPages":"#)
			.is_some_and(|pages| page < pages),
		entries: cards(&flight, r#""items":"#)?
			.into_iter()
			.map(Into::into)
			.collect(),
	})
}

pub fn absolute_url(url: String) -> String {
	if url.starts_with('/') {
		format!("{BASE_URL}{url}")
	} else {
		url
	}
}

pub fn timestamp(date: &str) -> Option<i64> {
	parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
}

pub fn status(status: &str) -> MangaStatus {
	match status {
		"ON_GOING" => MangaStatus::Ongoing,
		"COMPLETED" => MangaStatus::Completed,
		"ON_HOLD" => MangaStatus::Hiatus,
		"CANCELED" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

pub fn content_rating(rating: &str) -> ContentRating {
	match rating {
		"safe" => ContentRating::Safe,
		"suggestive" | "mature" => ContentRating::Suggestive,
		"erotica" => ContentRating::NSFW,
		_ => ContentRating::Unknown,
	}
}

pub fn viewer(kind: &str) -> Viewer {
	match kind {
		"manga" => Viewer::RightToLeft,
		"comic" => Viewer::LeftToRight,
		"manhwa" | "manhua" | "webtoon" => Viewer::Webtoon,
		_ => Viewer::Unknown,
	}
}
