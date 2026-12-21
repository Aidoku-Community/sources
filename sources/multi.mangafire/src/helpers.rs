use crate::{
	BASE_URL,
	models::{ApiChapter, ApiEntity, ApiTagsResponse},
	vrf::Keys,
};
use aidoku::{
	Result,
	alloc::{
		borrow::Cow,
		collections::BTreeMap,
		string::{String, ToString},
		vec::Vec,
	},
	helpers::uri::encode_uri_component,
	imports::{
		net::{Request, Response},
		std::current_date,
	},
	prelude::*,
};
use serde::de::DeserializeOwned;

type Params<'a> = [(Cow<'a, str>, Cow<'a, str>)];

fn api_request(path: &str, params: &Params, keys: &Keys) -> Result<Request> {
	let mut target = format!("/api/v2{path}");
	for (position, (key, value)) in params.iter().enumerate() {
		target.push(if position == 0 { '?' } else { '&' });
		target.push_str(&encode_uri_component(key.as_ref()));
		target.push('=');
		target.push_str(&encode_uri_component(value.as_ref()));
	}
	let vrf = keys.sign(&target, current_date());
	target.push(if params.is_empty() { '?' } else { '&' });
	target.push_str("vrf=");
	target.push_str(&vrf);

	Ok(Request::get(format!("{BASE_URL}{target}"))?
		.header("Accept", "application/json")
		.header("Referer", &format!("{BASE_URL}/")))
}

fn is_key_retired(response: &Response) -> bool {
	response.status_code() == 403
		&& response
			.get_string()
			.is_ok_and(|body| body.contains("\"key_retired\""))
}

fn parse_response<T: DeserializeOwned>(response: Response, keys: &Keys) -> Result<T> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaFire returned HTTP {status}");
	}
	let data = response.get_data()?;
	if response.get_header("X-Enc").as_deref() == Some("1") {
		Ok(serde_json::from_slice(&keys.decrypt(&data)?)?)
	} else {
		Ok(serde_json::from_slice(&data)?)
	}
}

// Sends in parallel; refreshes retired keys and retries once
pub fn api_get_all<T: DeserializeOwned, const N: usize>(
	requests: [(&str, &Params); N],
) -> Result<[T; N]> {
	let send = |keys: &Keys| {
		requests
			.iter()
			.map(|(path, params)| api_request(path, params, keys))
			.collect::<Result<Vec<_>>>()
			.map(Request::send_all)
	};
	let mut keys = Keys::get()?;
	let mut responses = send(&keys)?;
	if responses.iter().flatten().any(is_key_retired) {
		keys = Keys::refresh()?;
		responses = send(&keys)?;
	}
	responses
		.into_iter()
		.map(|response| parse_response(response?, &keys))
		.collect::<Result<Vec<_>>>()?
		.try_into()
		.map_err(|_| error!("Missing API response"))
}

pub fn api_get<T: DeserializeOwned>(path: &str, params: &Params) -> Result<T> {
	let [response] = api_get_all([(path, params)])?;
	Ok(response)
}

pub fn find_tag_id(keyword: &str, tag_type: &str) -> Result<Option<String>> {
	let response = api_get::<ApiTagsResponse>("/tags", &[("keyword".into(), keyword.into())])?;

	Ok(response
		.data
		.iter()
		.find(|tag| tag.tag_type == tag_type && tag.name.eq_ignore_ascii_case(keyword))
		.or_else(|| response.data.iter().find(|tag| tag.tag_type == tag_type))
		.map(|tag| tag.id.to_string()))
}

pub fn entity_titles(entities: Vec<ApiEntity>) -> Vec<String> {
	entities.into_iter().map(|entity| entity.name).collect()
}

pub fn api_tags(genres: Option<Vec<ApiEntity>>, themes: Option<Vec<ApiEntity>>) -> Vec<String> {
	genres
		.into_iter()
		.chain(themes)
		.flatten()
		.map(|entity| entity.name)
		.collect()
}

// Keeps one upload per number: the preferred release type, then the earliest upload.
pub fn merge_duplicates(chapters: Vec<ApiChapter>, prefer_official: bool) -> Vec<ApiChapter> {
	let rank = |chapter: &ApiChapter| {
		(
			(chapter.r#type.as_deref() == Some("official")) != prefer_official,
			chapter.created_at.unwrap_or(i64::MAX),
		)
	};
	let mut merged: Vec<ApiChapter> = Vec::new();
	let mut positions = BTreeMap::new();
	for chapter in chapters {
		match positions.get(&chapter.number.to_bits()) {
			Some(&position) => {
				if rank(&chapter) < rank(&merged[position]) {
					merged[position] = chapter;
				}
			}
			None => {
				positions.insert(chapter.number.to_bits(), merged.len());
				merged.push(chapter);
			}
		}
	}
	merged
}
