use crate::{
	Toonkotsu,
	api::{BASE_URL, json_request, parse},
	baka::KINDS,
	models::{PublisherList, TagList},
	settings,
};
use aidoku::{
	DynamicSettings, GroupSetting, MultiSelectSetting, PageSetting, Result, Setting,
	alloc::{String, Vec, format, string::ToString, vec},
	imports::net::Request,
};

/// The site's tag groups in its own order, by `/api/tags` group id.
pub const TAG_GROUPS: [(&str, &str); 4] = [
	("genre", "Genres"),
	("format", "Formats"),
	("theme", "Themes"),
	("content", "Content"),
];

/// The site's rule for showing a rated tag, where 1 is suggestive and 2 is adult.
pub fn shows_rated(rated: u8, ratings: &[String]) -> bool {
	let allows = |rating: &str| ratings.iter().any(|value| value == rating);
	(rated < 2 || allows("erotica") || allows("pornographic"))
		&& (rated < 1 || allows("suggestive"))
}

pub fn detailed_tag_ids(names: &str) -> Vec<String> {
	names
		.split(',')
		.map(str::trim)
		.filter(|name| !name.is_empty())
		.filter_map(|name| {
			KINDS.iter().find_map(|kind| {
				kind.tags
					.iter()
					.find(|(_, tag, _)| tag.eq_ignore_ascii_case(name))
					.map(|(id, ..)| id.to_string())
			})
		})
		.collect()
}

fn multi_select(
	key: String,
	title: &str,
	values: Vec<String>,
	titles: Option<Vec<String>>,
) -> Setting {
	MultiSelectSetting {
		key: key.into(),
		title: String::from(title).into(),
		values: values.into_iter().map(Into::into).collect(),
		titles: titles.map(|titles| titles.into_iter().map(Into::into).collect()),
		refreshes: Some(vec!["content".into(), "listings".into()]),
		..Default::default()
	}
	.into()
}

impl DynamicSettings for Toonkotsu {
	fn get_dynamic_settings(&self) -> Result<Vec<Setting>> {
		let ratings = settings::content_ratings();
		let mut responses = Request::send_all([
			json_request(format!("{BASE_URL}/api/tags"))?,
			json_request(format!("{BASE_URL}/api/publishers"))?,
		])
		.into_iter();
		let tags = responses
			.next()
			.and_then(|response| parse::<TagList>(response.ok()?).ok());
		let publishers = responses
			.next()
			.and_then(|response| parse::<PublisherList>(response.ok()?).ok());

		let mut items = Vec::new();
		if let Some(TagList { tags }) = tags {
			items.push(
				PageSetting {
					key: "blockedTagsPage".into(),
					title: "Blocked Tags".into(),
					items: TAG_GROUPS
						.iter()
						.map(|(group, title)| {
							let mut names = tags
								.iter()
								.filter(|tag| tag.group == *group)
								.map(|tag| tag.name.clone())
								.collect::<Vec<_>>();
							names.sort_unstable_by_key(|name| name.to_lowercase());
							names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
							multi_select(settings::blocked_tags_key(group), title, names, None)
						})
						.collect(),
					..Default::default()
				}
				.into(),
			);
		}
		if let Some(PublisherList { publishers }) = publishers {
			// The site lists some publishers twice.
			let mut names = publishers
				.into_iter()
				.map(|publisher| publisher.name)
				.collect::<Vec<_>>();
			names.sort_unstable_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
			names.dedup();
			items.push(multi_select(
				"blockedPublishers".into(),
				"Blocked Publishers",
				names,
				None,
			));
		}
		items.push(
			PageSetting {
				key: "blockedDetailedTagsPage".into(),
				title: "Blocked Detailed Tags".into(),
				items: KINDS
					.iter()
					.map(|kind| {
						let (ids, names) = kind
							.tags
							.iter()
							.filter(|(.., rated)| shows_rated(*rated, &ratings))
							.map(|(id, name, _)| (id.to_string(), String::from(*name)))
							.unzip();
						multi_select(
							settings::blocked_detailed_tags_key(kind.id),
							kind.name,
							ids,
							Some(names),
						)
					})
					.collect(),
				..Default::default()
			}
			.into(),
		);

		Ok(vec![
			GroupSetting {
				key: "blocked".into(),
				title: "Blocked and Hidden".into(),
				footer: Some(
					"Titles with any of these are left out of the home page, listings and search, \
					 unless a search asks for them. Blocked detailed tags apply to search and \
					 the rows the site browses."
						.into(),
				),
				items,
				..Default::default()
			}
			.into(),
		])
	}
}
