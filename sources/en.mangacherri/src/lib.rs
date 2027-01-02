#![no_std]

use aidoku::{Source, prelude::*};
use mangafruit::{Impl, MangaFruit, Params, Row, RowStyle};

struct MangaCherri;

impl Impl for MangaCherri {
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
			base_url: "https://mangacherri.com".into(),
			home_path: "/home",
			featured: None,
			rows: &[
				Row {
					heading: "New chapter blooms",
					title: "Latest Updates",
					listing: "latest",
					style: RowStyle::Chapters,
				},
				Row {
					heading: "Most viewed manga",
					title: "Most Viewed",
					listing: "browse?sort=popular",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "Stories still unfolding",
					title: "Stories Still Unfolding",
					listing: "ongoing",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "Happily ever after",
					title: "Completed",
					listing: "completed",
					style: RowStyle::Scroller,
				},
				Row {
					heading: "First encounters",
					title: "Recently Added",
					listing: "browse?sort=added",
					style: RowStyle::Scroller,
				},
			],
			series_in_reader: false,
		}
	}
}

register_source!(
	MangaFruit<MangaCherri>,
	Home,
	ListingProvider,
	DeepLinkHandler
);
