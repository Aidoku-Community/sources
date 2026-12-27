use crate::{
	LGBToon,
	api::{SORTS, SearchParams},
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	ListingKind, Manga, Result,
	alloc::Vec,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};

#[derive(Clone, Copy)]
pub enum Layout {
	Featured,
	Chapters,
	Row,
}

const FEATURED_SIZE: u8 = 10;
const ROW_SIZE: u8 = 24;

pub const SECTIONS: [(&str, &str, &str, Layout); 3] = [
	(
		SORTS[1],
		"Trending (Week)",
		"Trending Now",
		Layout::Featured,
	),
	(
		SORTS[0],
		"Latest Updates",
		"Fresh Chapters",
		Layout::Chapters,
	),
	(SORTS[2], "New", "Recently Added", Layout::Row),
];

fn component(title: &str, subtitle: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: Some(subtitle.into()),
		value,
	}
}

impl Home for LGBToon {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: SECTIONS
				.iter()
				.map(|(_, title, subtitle, layout)| {
					component(
						title,
						subtitle,
						match layout {
							Layout::Featured => HomeComponentValue::empty_big_scroller(),
							Layout::Chapters => HomeComponentValue::empty_manga_chapter_list(),
							Layout::Row => HomeComponentValue::empty_scroller(),
						},
					)
				})
				.collect(),
		}));

		let searches: Vec<_> = SECTIONS
			.iter()
			.map(|(sort, ..)| SearchParams::sorted(sort))
			.collect();
		let requests = searches
			.iter()
			.zip(SECTIONS)
			.map(|(search, (.., layout))| {
				let size = if matches!(layout, Layout::Featured) {
					FEATURED_SIZE
				} else {
					ROW_SIZE
				};
				search.request(1, size)
			})
			.collect::<Result<Vec<_>>>()?;

		let mut failure = None;
		let mut components = Vec::new();
		for ((search, (sort, title, subtitle, layout)), response) in searches
			.iter()
			.zip(SECTIONS)
			.zip(Request::send_all(requests))
		{
			let titles = match response
				.map_err(Into::into)
				.and_then(|response| search.titles(response))
			{
				Ok((titles, _)) => titles,
				Err(error) => {
					failure = Some(error);
					continue;
				}
			};
			let listing = || {
				Some(Listing {
					id: sort.into(),
					name: title.into(),
					kind: ListingKind::Default,
				})
			};
			let value = match layout {
				Layout::Featured => HomeComponentValue::BigScroller {
					entries: titles
						.into_iter()
						.filter_map(|title| title.into_featured().ok())
						.collect(),
					auto_scroll_interval: Some(5.0),
				},
				Layout::Chapters => HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: titles
						.into_iter()
						.filter_map(|title| title.into_latest())
						.collect(),
					listing: listing(),
				},
				Layout::Row => HomeComponentValue::Scroller {
					entries: titles
						.into_iter()
						.filter_map(|title| Manga::try_from(title).ok().map(Link::from))
						.collect(),
					listing: listing(),
				},
			};
			components.push(component(title, subtitle, value));
		}
		if components.is_empty() {
			return Err(failure.unwrap_or_else(|| error!("No home sections")));
		}
		Ok(HomeLayout { components })
	}
}
