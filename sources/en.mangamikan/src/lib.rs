#![no_std]

use aidoku::{Source, prelude::*};
use mangafruit::{Featured, Impl, MangaFruit, Params, Row, RowStyle};

struct MangaMikan;

impl Impl for MangaMikan {
	const SORTS: &[&str] = &[
		"updated",
		"added",
		"popular",
		"chapters",
		"title",
		"title_desc",
	];

	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://mangamikan.com".into(),
			home_path: "/home",
			featured: Some(Featured::Slides {
				title: "Readers' Favourite",
			}),
			rows: &[
				Row {
					heading: "Most read",
					title: "Most Read",
					listing: "browse?sort=popular",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "New on the shelf",
					title: "New on the Shelf",
					listing: "browse?sort=added",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "Latest updates",
					title: "Latest Updates",
					listing: "latest",
					style: RowStyle::Chapters,
				},
				Row {
					heading: "Ongoing series",
					title: "Ongoing Series",
					listing: "ongoing",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "Complete stories",
					title: "Complete Stories",
					listing: "completed",
					style: RowStyle::Scroller,
				},
			],
			series_in_reader: false,
		}
	}
}

register_source!(
	MangaFruit<MangaMikan>,
	Home,
	ListingProvider,
	DeepLinkHandler
);
