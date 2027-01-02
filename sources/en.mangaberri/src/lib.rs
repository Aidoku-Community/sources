#![no_std]

use aidoku::{Source, prelude::*};
use mangafruit::{Featured, Impl, MangaFruit, Params, Row, RowStyle};

struct MangaBerri;

impl Impl for MangaBerri {
	const SORTS: &[&str] = &["latest", "popular", "title"];

	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://mangaberri.com".into(),
			home_path: "/discover",
			featured: Some(Featured::List {
				title: "Most Read",
				path: "/browse?sort=popular",
			}),
			rows: &[
				Row {
					heading: "Popular manga.",
					title: "Popular",
					listing: "browse?sort=popular",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "Latest updates.",
					title: "Latest Updates",
					listing: "browse?sort=latest",
					style: RowStyle::Scroller,
				},
			],
			series_in_reader: true,
		}
	}
}

register_source!(
	MangaFruit<MangaBerri>,
	Home,
	ListingProvider,
	DeepLinkHandler
);
