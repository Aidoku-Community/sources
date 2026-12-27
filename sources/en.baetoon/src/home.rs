use crate::{
	BaeToon,
	api::{BASE_URL, Exclusions, SORTS, get},
	models::{ApiResponse, Home as HomeData, Title},
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, ListingKind, Manga, Result,
	alloc::{Vec, format},
	prelude::*,
};

fn listing(sort: &str, name: &str) -> Listing {
	Listing {
		id: sort.into(),
		name: name.into(),
		kind: ListingKind::Default,
	}
}

fn row(titles: Vec<Title>, listing: Option<Listing>) -> HomeComponentValue {
	HomeComponentValue::Scroller {
		entries: titles
			.into_iter()
			.filter_map(|title| Manga::try_from(title).ok().map(Link::from))
			.collect(),
		listing,
	}
}

pub fn build_home(home: HomeData, exclusions: &Exclusions) -> Result<HomeLayout> {
	let allowed = |titles: Vec<Title>| -> Vec<Title> {
		titles
			.into_iter()
			.filter(|title| exclusions.allows(title))
			.collect()
	};
	let mut trending = allowed(home.hot_today);
	trending.truncate(10);
	let sections = [
		(
			"Featured",
			HomeComponentValue::BigScroller {
				entries: allowed(home.spotlight)
					.into_iter()
					.filter_map(|title| title.into_featured().ok())
					.collect(),
				auto_scroll_interval: Some(5.0),
			},
		),
		("Top 10 Trending", row(trending, None)),
		(
			"Latest Korean Manhwa Releases",
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: allowed(home.latest_updates)
					.into_iter()
					.filter_map(Title::into_latest)
					.collect(),
				listing: Some(listing(SORTS[1], "Latest Updates")),
			},
		),
		(
			"Hot Action & Fantasy Manhwa (All-Time)",
			row(allowed(home.sidebar_hot.all_time), None),
		),
		(
			"Newly Added Korean Manhwa",
			row(
				allowed(home.recent_added),
				Some(listing(SORTS[0], "Recently Added")),
			),
		),
	];
	let components: Vec<_> = sections
		.into_iter()
		.filter(|(_, value)| match value {
			HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
			_ => false,
		})
		.map(|(title, value)| HomeComponent {
			title: Some(title.into()),
			subtitle: None,
			value,
		})
		.collect();
	if components.is_empty() {
		bail!("No home sections");
	}
	Ok(HomeLayout { components })
}

impl Home for BaeToon {
	fn get_home(&self) -> Result<HomeLayout> {
		let home = get::<ApiResponse<HomeData>>(&format!("{BASE_URL}/api/home"))?.data;
		build_home(home, &Exclusions::new())
	}
}
