use crate::{
	BASE_URL, Cyrisia,
	helpers::{library, library_requests, merge_labels},
	models::{Picks, Series, Updates},
	settings,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Manga, MangaWithChapter, Result,
	alloc::{Vec, vec},
	imports::net::{Request, RequestError, Response},
	prelude::*,
	serde::de::DeserializeOwned,
};
use core::cmp::Reverse;

const ROW_SIZE: usize = 20;

pub fn layout(library: &[Series], picks: &Picks, updates: Updates) -> HomeLayout {
	let show_mature = settings::show_mature();
	let hide_mtl = settings::hide_mtl();
	let label_novels = settings::label_novels();
	let visible: Vec<&Series> = library
		.iter()
		.filter(|series| series.is_visible(show_mature, hide_mtl))
		.collect();
	let find = |name: &str| visible.iter().find(|series| series.name == name);
	let scroller = |series: &[&Series]| HomeComponentValue::Scroller {
		entries: series
			.iter()
			.take(ROW_SIZE)
			.map(|series| series.manga(label_novels).into())
			.collect(),
		listing: None,
	};

	let picks: Vec<Manga> = picks
		.series
		.iter()
		.filter_map(|name| {
			let series = find(name)?;
			Some(Manga {
				tags: Some(merge_labels(series.metadata.labels().cloned())),
				..series.manga(label_novels)
			})
		})
		.collect();
	let updates: Vec<MangaWithChapter> = updates
		.series
		.into_iter()
		.filter_map(|update| {
			let series = find(&update.name)?;
			update.with_manga(series, label_novels)
		})
		.collect();
	let mut trending = visible.clone();
	// Stable, so ties keep the library's order of popularity
	trending.sort_by_key(|series| Reverse(series.week));

	let components = vec![
		(
			"Cyrisia's Picks",
			HomeComponentValue::BigScroller {
				entries: picks,
				auto_scroll_interval: Some(6.0),
			},
		),
		("Popular", scroller(&visible)),
		("Trending This Week", scroller(&trending)),
		(
			"Latest Updates",
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: updates,
				listing: None,
			},
		),
	];
	HomeLayout {
		components: components
			.into_iter()
			.filter(|(_, value)| match value {
				HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
				HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
				HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
				_ => true,
			})
			.map(|(title, value)| HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value,
			})
			.collect(),
	}
}

// A row that doesn't load is left out
fn feed<T: Default + DeserializeOwned>(
	response: Option<core::result::Result<Response, RequestError>>,
) -> T {
	response
		.and_then(|response| response.ok()?.get_json_owned().ok())
		.unwrap_or_default()
}

impl Home for Cyrisia {
	fn get_home(&self) -> Result<HomeLayout> {
		let requests = library_requests()?.into_iter().chain([
			Request::get(format!("{BASE_URL}/api/monthly-picks"))?,
			Request::get(format!(
				"{BASE_URL}/api/account/catalog/recent?days=60&limit=30"
			))?,
		]);
		let mut responses = Request::send_all(requests).into_iter();
		// Also refreshes the library that search reads
		*self.library.borrow_mut() = library(&mut responses)?;
		let (picks, updates) = (feed(responses.next()), feed(responses.next()));
		Ok(layout(&self.library.borrow(), &picks, updates))
	}
}
