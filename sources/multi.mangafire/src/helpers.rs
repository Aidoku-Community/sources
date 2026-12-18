use crate::{
	BASE_URL,
	models::{ApiEntity, ApiTagsResponse},
	vrf,
};
use aidoku::{
	Result,
	alloc::{
		borrow::Cow,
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

pub fn api_request<'a>(path: &str, params: &[(Cow<'a, str>, Cow<'a, str>)]) -> Result<Request> {
	let mut target = format!("/api/v2{path}");
	for (position, (key, value)) in params.iter().enumerate() {
		target.push(if position == 0 { '?' } else { '&' });
		target.push_str(&encode_uri_component(key.as_ref()));
		target.push('=');
		target.push_str(&encode_uri_component(value.as_ref()));
	}
	let vrf = vrf::sign(&target, current_date());
	target.push(if params.is_empty() { '?' } else { '&' });
	target.push_str("vrf=");
	target.push_str(&vrf);

	Ok(Request::get(format!("{BASE_URL}{target}"))?
		.header("Accept", "application/json")
		.header("Referer", &format!("{BASE_URL}/")))
}

pub fn parse_response<T: DeserializeOwned>(response: Response) -> Result<T> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaFire returned HTTP {status}");
	}
	let data = response.get_data()?;
	if response.get_header("X-Enc").as_deref() == Some("1") {
		Ok(serde_json::from_slice(&vrf::decrypt(&data)?)?)
	} else {
		Ok(serde_json::from_slice(&data)?)
	}
}

pub fn api_get<T: DeserializeOwned>(
	path: &str,
	params: &[(Cow<'_, str>, Cow<'_, str>)],
) -> Result<T> {
	parse_response(api_request(path, params)?.send()?)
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
	let mut tags = Vec::new();
	if let Some(genres) = genres {
		tags.extend(entity_titles(genres));
	}
	if let Some(themes) = themes {
		tags.extend(entity_titles(themes));
	}
	tags
}
