use crate::{
	ParadiseScans,
	helpers::{listing_params, parse, series_request},
	models::{Series, SeriesPage},
	settings,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, MangaWithChapter,
	Result,
	alloc::{Vec, collections::BTreeSet},
	imports::net::Request,
	prelude::*,
};

const FEEDS: [&str; 5] = ["featured", "new", "latest", "free", "completed"];

// The site's hero turns through its featured, new and updated series
const FEATURED_PER_FEED: usize = 4;

pub fn layout(feeds: [Vec<Series>; 5]) -> HomeLayout {
	let [featured, new, latest, free, completed] = feeds;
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
	let mut seen = BTreeSet::new();
	let hero = [&featured, &new, &latest]
		.into_iter()
		.flat_map(|feed| feed.iter().take(FEATURED_PER_FEED))
		.filter(|series| seen.insert(series.slug.as_str()))
		.cloned()
		.map(Series::into_featured)
		.collect();
	let updates = latest
		.into_iter()
		.filter_map(|mut series| {
			let chapter = series.latest_chapter.take()?.into();
			Some(MangaWithChapter {
				manga: series.into(),
				chapter,
			})
		})
		.collect();
	let components = [
		(
			"Featured Now",
			HomeComponentValue::BigScroller {
				entries: hero,
				auto_scroll_interval: Some(8.0),
			},
		),
		(
			"Featured Stories",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(3),
				entries: links(featured),
				listing: listing("featured", "Featured Stories"),
			},
		),
		(
			"New Series",
			HomeComponentValue::Scroller {
				entries: links(new),
				listing: listing("new", "New Series"),
			},
		),
		(
			"Latest Updates",
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: updates,
				listing: listing("latest", "Latest Updates"),
			},
		),
		(
			"Free to Start",
			HomeComponentValue::Scroller {
				entries: links(free),
				listing: listing("free", "Free to Start"),
			},
		),
		(
			"Binge from Start to Finish",
			HomeComponentValue::Scroller {
				entries: links(completed),
				listing: listing("completed", "Binge from Start to Finish"),
			},
		),
	]
	.into_iter()
	.filter(|(_, value)| match value {
		HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
		HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
		HomeComponentValue::MangaList { entries, .. }
		| HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
		_ => true,
	})
	.map(|(title, value)| HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	})
	.collect();
	HomeLayout { components }
}

impl Home for ParadiseScans {
	fn get_home(&self) -> Result<HomeLayout> {
		let levels = settings::content_levels();
		if levels.is_empty() {
			return Ok(HomeLayout::default());
		}
		let requests = FEEDS
			.into_iter()
			.filter_map(listing_params)
			.map(|params| series_request(params, 1, &levels))
			.collect::<Result<Vec<_>>>()?;
		let mut responses = Request::send_all(requests).into_iter();
		let mut failure = None;
		let feeds = FEEDS.map(|_| {
			let feed = responses
				.next()
				.ok_or(error!("Paradise Scans sent no home page"))
				.and_then(|response| parse::<SeriesPage>(response?));
			match feed {
				Ok(feed) => feed.data,
				Err(error) => {
					failure = Some(error);
					Vec::new()
				}
			}
		});
		let layout = layout(feeds);
		match failure {
			Some(error) if layout.components.is_empty() => Err(error),
			_ => Ok(layout),
		}
	}
}
