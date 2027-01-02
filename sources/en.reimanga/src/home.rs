use crate::{
	ReiManga,
	helpers::{api_request, parse},
	models::{Series, SeriesPage},
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, Result,
	alloc::{Vec, vec},
	imports::net::Request,
	prelude::*,
};

const FEEDS: [&str; 5] = [
	"/trending?limit=10&full=1",
	"/most-read?limit=30&period=week",
	"/new?limit=12",
	"/latest-updates?limit=18",
	"?sort=scored&limit=24",
];

pub fn layout(feeds: [Vec<Series>; 5]) -> HomeLayout {
	let [featured, most_read, new, latest, top_rated] = feeds;
	let listing = |id: &str, name: &str| {
		Some(Listing {
			id: id.into(),
			name: name.into(),
			..Default::default()
		})
	};
	let links = |series: Vec<Series>| -> Vec<Link> {
		series
			.into_iter()
			.map(|series| Manga::from(series).into())
			.collect()
	};
	let components = vec![
		(
			"Featured",
			featured.is_empty(),
			HomeComponentValue::BigScroller {
				entries: featured.into_iter().map(Series::into_featured).collect(),
				auto_scroll_interval: Some(6.0),
			},
		),
		(
			"Most Read This Week",
			most_read.is_empty(),
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(4),
				entries: links(most_read),
				listing: None,
			},
		),
		(
			"New Manga",
			new.is_empty(),
			HomeComponentValue::Scroller {
				entries: links(new),
				listing: listing("newest", "New Manga"),
			},
		),
		(
			"Latest Updates",
			latest.is_empty(),
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: latest.into_iter().filter_map(Series::into_update).collect(),
				listing: listing("latest", "Latest Updates"),
			},
		),
		(
			"Top Rated",
			top_rated.is_empty(),
			HomeComponentValue::Scroller {
				entries: links(top_rated),
				listing: listing("scored", "Top Rated"),
			},
		),
	];
	HomeLayout {
		components: components
			.into_iter()
			.filter(|(_, is_empty, _)| !is_empty)
			.map(|(title, _, value)| HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value,
			})
			.collect(),
	}
}

impl Home for ReiManga {
	fn get_home(&self) -> Result<HomeLayout> {
		let requests = FEEDS
			.into_iter()
			.map(api_request)
			.collect::<Result<Vec<_>>>()?;
		let mut responses = Request::send_all(requests).into_iter();
		let mut failure = None;
		let feeds = core::array::from_fn(|index| {
			let feed = responses
				.next()
				.ok_or(error!("ReiManga sent no home page"))
				.and_then(|response| {
					let response = response?;
					// Trending and most read are bare lists
					if index < 2 {
						parse(response)
					} else {
						parse::<SeriesPage>(response).map(|page| page.data)
					}
				});
			feed.unwrap_or_else(|error| {
				failure = Some(error);
				Vec::new()
			})
		});
		let layout = layout(feeds);
		match failure {
			Some(error) if layout.components.is_empty() => Err(error),
			_ => Ok(layout),
		}
	}
}
