use aidoku::{
	alloc::{String, Vec},
	prelude::*,
};

fn valid_slug(value: &str) -> bool {
	!value.is_empty()
		&& value
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

// Aidoku's series header shows authors, so retain the proper artist field
// and expose a clearly labeled artist credit alongside the website synopsis.
pub fn description_with_artists(synopsis: Option<&str>, artists: &[String]) -> Option<String> {
	let synopsis = synopsis
		.map(str::trim)
		.filter(|text| !text.is_empty() && !text.eq_ignore_ascii_case("n/a"));
	let artists = artists
		.iter()
		.map(|artist| artist.trim())
		.filter(|artist| !artist.is_empty())
		.collect::<Vec<_>>();
	let credit = if artists.is_empty() {
		None
	} else {
		let label = if artists.len() == 1 {
			"Artist"
		} else {
			"Artists"
		};
		Some(format!("{label}: {}", artists.join(", ")))
	};
	match (synopsis, credit) {
		(Some(synopsis), Some(credit)) => Some(format!("{synopsis}\n\n{credit}")),
		(Some(synopsis), None) => Some(synopsis.into()),
		(None, credit) => credit,
	}
}

pub fn valid_image_url(url: &str) -> bool {
	let lower = url.to_ascii_lowercase();
	(url.starts_with("https://") || url.starts_with("http://"))
		&& !lower.contains("placeholder")
		&& !lower.contains("/grey.")
		&& !lower.contains("/gray.")
}

pub fn issue_number(title: &str) -> Option<f32> {
	let lower = title.trim().to_ascii_lowercase();
	let number = lower
		.strip_prefix("issue")?
		.trim()
		.strip_prefix('#')?
		.trim();
	if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
		return None;
	}
	number.parse().ok()
}

pub fn item_url(key: &str) -> Option<String> {
	valid_slug(key).then(|| format!("https://www.zipcomic.com/{key}"))
}

fn path_key(url: &str) -> Option<&str> {
	let path = [
		"https://www.zipcomic.com/",
		"https://zipcomic.com/",
		"http://www.zipcomic.com/",
		"http://zipcomic.com/",
	]
	.into_iter()
	.find_map(|base| url.strip_prefix(base))?;
	let key = path.split(['?', '#']).next()?.trim_end_matches('/');
	valid_slug(key).then_some(key)
}

pub fn series_key(url: &str) -> Option<&str> {
	path_key(url).filter(|key| {
		!key.contains("-issue-")
			&& !matches!(
				*key,
				"search" | "comic-list" | "about" | "contact" | "TOS" | "tos"
			)
	})
}

/// The series and issue keys in an issue link, such as `/{series}-issue-10`.
pub fn issue_keys(url: &str) -> Option<(&str, &str)> {
	let key = path_key(url)?;
	let (series, _) = key.split_once("-issue-")?;
	(!series.is_empty()).then_some((series, key))
}
