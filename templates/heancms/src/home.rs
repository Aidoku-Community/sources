use crate::{
	Feed, Layout, Params, Row,
	helpers::{adult_path, check_response, request},
	models::{Banner, Paginated, Series},
	rsc, settings,
};
use aidoku::{
	AidokuError, HashMap, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link,
	LinkValue, Listing, MangaWithChapter, Result,
	alloc::{String, Vec, vec},
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

const PAGE: &str = "/";

// What each path answered
pub type Answers = HashMap<String, Value>;

// The path to request, and where in its answer the series are
fn split_path(path: &'static str) -> (&'static str, &'static str) {
	path.split_once('#').unwrap_or((path, ""))
}

fn read<T: DeserializeOwned>(answers: &Answers, row: &Row) -> Result<Vec<T>> {
	let missing = || error!("A home section is missing");
	let section = |title: Option<&str>, keys: &[&str]| -> Result<Vec<&Value>> {
		let section = answers
			.get(PAGE)
			.and_then(Value::as_array)
			.and_then(|sections| {
				sections.iter().find(|section| {
					let name = section["title"]
						.as_str()
						.or_else(|| section["section"]["title"].as_str());
					// Some titles end in an emoji, and some sections have none
					title.map_or(name.is_none(), |title| {
						name.is_some_and(|name| name.starts_with(title))
					}) && keys.iter().all(|key| section[*key].is_array())
				})
			})
			.ok_or_else(missing)?;
		Ok(keys.iter().map(|key| &section[*key]).collect())
	};
	let lists = match row.feed {
		Feed::Api(path) => {
			let (path, pointer) = split_path(path);
			vec![
				answers
					.get(path)
					.and_then(|answer| answer.pointer(pointer))
					.ok_or_else(missing)?,
			]
		}
		Feed::Page(keys) => section(row.title, keys)?,
		Feed::Untitled(keys) => section(None, keys)?,
	};
	let mut items = Vec::new();
	for list in lists {
		items.extend(Vec::<T>::deserialize(list)?);
	}
	Ok(items)
}

fn fill(
	params: &Params,
	row: &Row,
	answers: &Answers,
	hidden: &[String],
) -> Result<HomeComponentValue> {
	let label_novels = settings::label_novels();
	let is_shown = |series: &Series| !hidden.contains(&series.series_slug);
	let series = || -> Result<Vec<Series>> {
		let mut series = read(answers, row)?;
		series.retain(is_shown);
		Ok(series)
	};
	let links = || -> Result<Vec<Link>> {
		Ok(series()?
			.into_iter()
			.map(|series| series.card(params, label_novels).into())
			.collect())
	};
	let listing = row.listing.zip(row.title).map(|(id, title)| Listing {
		id: id.into(),
		name: title.into(),
		..Default::default()
	});
	Ok(match row.layout {
		Layout::Banners => HomeComponentValue::ImageScroller {
			links: read::<Banner>(answers, row)?
				.into_iter()
				.filter(|banner| !banner.is_hidden && is_shown(&banner.series))
				.map(|banner| {
					let manga = banner.series.card(params, label_novels);
					Link {
						title: manga.title.clone(),
						image_url: Some(banner.banner),
						value: Some(LinkValue::Manga(manga)),
						..Default::default()
					}
				})
				.collect(),
			auto_scroll_interval: Some(6.0),
			// The banners are about 5:2
			width: Some(350),
			height: Some(140),
		},
		Layout::BigScroller => HomeComponentValue::BigScroller {
			entries: series()?
				.into_iter()
				.map(|series| series.featured(params, label_novels))
				.collect(),
			auto_scroll_interval: Some(5.0),
		},
		Layout::Scroller => HomeComponentValue::Scroller {
			entries: links()?,
			listing,
		},
		Layout::Ranking => HomeComponentValue::MangaList {
			ranking: true,
			page_size: Some(4),
			entries: links()?,
			listing: None,
		},
		Layout::Updates => {
			let show_locked = settings::show_locked();
			let mut series = series()?;
			// The page lists comics and novels apart
			if let Feed::Page(_) = row.feed {
				series.sort_unstable_by(|a, b| b.latest.cmp(&a.latest));
			}
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: series
					.into_iter()
					.filter_map(|mut series| {
						let chapter = series.newest_chapter(show_locked)?;
						Some(MangaWithChapter {
							manga: series.card(params, label_novels),
							chapter,
						})
					})
					.collect(),
				listing,
			}
		}
	})
}

fn component(title: Option<&str>, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: title.map(Into::into),
		subtitle: None,
		value,
	}
}

pub fn components(
	params: &Params,
	answers: &Answers,
	hidden: &[String],
	failure: &mut Option<AidokuError>,
) -> Vec<HomeComponent> {
	params
		.home_rows
		.iter()
		.filter_map(|row| {
			fill(params, row, answers, hidden)
				.map(|value| component(row.title, value))
				.map_err(|error| failure.get_or_insert(error))
				.ok()
		})
		.filter(|component| match &component.value {
			HomeComponentValue::ImageScroller { links, .. } => !links.is_empty(),
			HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaList { entries, .. }
			| HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
			_ => false,
		})
		.collect()
}

pub fn get_home(params: &Params) -> Result<HomeLayout> {
	send_partial_result(&HomePartialResult::Layout(HomeLayout {
		components: params
			.home_rows
			.iter()
			.map(|row| {
				let value = match row.layout {
					Layout::Banners => HomeComponentValue::empty_image_scroller(),
					Layout::BigScroller => HomeComponentValue::empty_big_scroller(),
					Layout::Scroller => HomeComponentValue::empty_scroller(),
					Layout::Ranking => HomeComponentValue::empty_manga_list(),
					Layout::Updates => HomeComponentValue::empty_manga_chapter_list(),
				};
				component(row.title, value)
			})
			.collect(),
	}));

	let adult_path = adult_path(params);
	let mut paths: Vec<&str> = adult_path.as_deref().into_iter().collect();
	// Several rows can share one answer
	for row in &params.home_rows {
		let path = match row.feed {
			Feed::Api(path) => split_path(path).0,
			Feed::Page(_) | Feed::Untitled(_) => PAGE,
		};
		if !paths.contains(&path) {
			paths.push(path);
		}
	}
	let requests = paths
		.iter()
		.map(|path| match *path {
			PAGE => Ok(Request::get(format!("{}{PAGE}", params.base_url))?.header("RSC", "1")),
			path => request(params, path),
		})
		.collect::<Result<Vec<_>>>()?;
	let mut answers = Answers::new();
	let mut failure = None;
	for (path, response) in paths.iter().zip(Request::send_all(requests)) {
		let answer = response
			.map_err(AidokuError::from)
			.and_then(check_response)
			.and_then(|response| match *path {
				PAGE => Ok(page_sections(params, &response.get_string()?)),
				_ => response.get_json_owned(),
			});
		match answer {
			Ok(answer) => {
				answers.insert(String::from(*path), answer);
			}
			Err(error) => {
				failure.get_or_insert(error);
			}
		}
	}
	// Without the list of adult series, every row could show one
	let mut hidden = Vec::new();
	if let Some(path) = &adult_path {
		let Some(answer) = answers.remove(path) else {
			return Err(failure.unwrap_or_else(|| error!("No home sections")));
		};
		let adult: Paginated<Series> = serde_json::from_value(answer)?;
		hidden.extend(adult.data.into_iter().map(|series| series.series_slug));
	}
	let components = components(params, &answers, &hidden, &mut failure);
	if components.is_empty() {
		return Err(failure.unwrap_or_else(|| error!("No home sections")));
	}
	Ok(HomeLayout { components })
}

pub fn page_sections(params: &Params, flight: &str) -> Value {
	let keys: Vec<&str> = params
		.home_rows
		.iter()
		.filter_map(|row| match row.feed {
			Feed::Page(keys) | Feed::Untitled(keys) => Some(keys),
			Feed::Api(_) => None,
		})
		.flatten()
		.copied()
		.collect();
	Value::Array(rsc::sections(flight, &keys))
}
