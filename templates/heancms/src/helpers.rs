use crate::{
	Params, markdown,
	models::{Named, Paginated, Series},
	settings,
};
use aidoku::{
	ContentRating, MangaPageResult, MangaStatus, Page, PageContent, Result,
	alloc::{String, Vec, vec},
	helpers::uri::{QueryParameters, encode_uri_component},
	imports::{
		html::Html,
		net::{Request, Response},
	},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub fn request(params: &Params, path: &str) -> Result<Request> {
	Ok(Request::get(format!("{}{path}", params.api_url))?
		.header("Referer", &format!("{}/", params.base_url)))
}

pub fn check_response(response: Response) -> Result<Response> {
	match response.status_code() {
		200..300 => Ok(response),
		404 => bail!("The site couldn't find this. It may have been removed."),
		status => bail!("The site answered HTTP {status}"),
	}
}

pub fn fetch<T: DeserializeOwned>(params: &Params, path: &str) -> Result<T> {
	check_response(request(params, path)?.send()?)?.get_json_owned()
}

// The adult series, when the setting hides them: no list says which of its series they are
pub fn adult_path(params: &Params) -> Option<String> {
	let tags = params.adult_tags.filter(|_| !settings::show_adult())?;
	let mut qs = QueryParameters::new();
	qs.push("tags_ids", Some(&format!("[{tags}]")));
	qs.push_encoded("match", Some("or"));
	qs.push_encoded("perPage", Some("60"));
	Some(format!("/query?{qs}"))
}

pub fn browse_page(
	params: &Params,
	qs: &QueryParameters,
	page: i32,
	adult_path: Option<String>,
) -> Result<MangaPageResult> {
	let mut requests = vec![request(params, &format!("/query?{qs}"))?];
	if let Some(path) = adult_path {
		requests.push(request(params, &path)?);
	}
	let mut results = Request::send_all(requests)
		.into_iter()
		.map(|response| check_response(response?)?.get_json_owned::<Paginated<Series>>())
		.collect::<Result<Vec<_>>>()?;
	let hidden: Vec<String> = results
		.drain(1..)
		.flat_map(|result| result.data)
		.map(|series| series.series_slug)
		.collect();
	let label_novels = settings::label_novels();
	Ok(MangaPageResult {
		has_next_page: results.iter().any(|result| page < result.meta.last_page),
		entries: results
			.into_iter()
			.flat_map(|result| result.data)
			.filter(|series| !hidden.contains(&series.series_slug))
			.map(|series| series.card(params, label_novels))
			.collect(),
	})
}

pub fn manga_url(params: &Params, key: &str) -> String {
	format!("{}/series/{key}", params.base_url)
}

pub fn cover_url(params: &Params, url: &str) -> String {
	if params.resize_covers {
		format!(
			"{}/_next/image?url={}&w=384&q=75",
			params.base_url,
			encode_uri_component(url)
		)
	} else {
		url.into()
	}
}

pub fn status(status: &str) -> MangaStatus {
	match status.to_lowercase().as_str() {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		"hiatus" => MangaStatus::Hiatus,
		"canceled" | "dropped" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

pub fn content_rating(tags: &[Named]) -> ContentRating {
	let has = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.name.as_str()));
	if has(&["Adult", "Smut", "R-18"]) {
		ContentRating::NSFW
	} else if has(&["Ecchi", "Mature"]) {
		ContentRating::Suggestive
	} else if tags.is_empty() {
		ContentRating::Unknown
	} else {
		ContentRating::Safe
	}
}

pub fn credits(names: &str) -> Vec<String> {
	let mut credits: Vec<String> = Vec::new();
	for name in names.split([',', '/', '&', '|']).map(str::trim) {
		if !matches!(name, "" | "-") && !credits.iter().any(|credit| credit == name) {
			credits.push(name.into());
		}
	}
	credits
}

fn html_text(html: &str) -> Option<String> {
	let body = Html::parse(html).ok()?.select_first("body")?;
	Some(markdown::parse(&body)).filter(|text| !text.is_empty())
}

pub fn description(text: &str) -> Option<String> {
	match text.trim() {
		"" | "-" => None,
		html if html.contains('<') => html_text(html),
		// The rest are written in Markdown
		text => Some(text.lines().collect::<Vec<_>>().join("  \n")),
	}
}

// The text reader needs a single text page
pub fn text_page(html: &str) -> Result<Vec<Page>> {
	let Some(text) = html_text(html) else {
		bail!("This chapter has no text");
	};
	Ok(vec![Page {
		content: PageContent::text(text),
		..Default::default()
	}])
}
