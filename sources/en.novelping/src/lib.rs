#![no_std]
use aidoku::{Source, prelude::*};
use readnovelfull::{Chapters, Impl, Params, ReadNovelFull, Search, Theme};

const BASE_URL: &str = "https://novelping.com";

struct NovelPing;

impl Impl for NovelPing {
	const SORTS: &[&str] = &[
		"LASTEST", "NEW", "ALL_TIME", "POPULAR", "RATING", "CHAPTERS",
	];

	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			novel_path: "/book/",
			html_pages: false,
			page_paths: false,
			theme: Theme::ReadNovelFull,
			chapters: Chapters::Archive,
			// Without a keyword or filter the search lists nothing, and a minimum of 0 drops
			// genre exclusions.
			search: Search::Combined("ajax/search-results?advanced=1", &[("min_chapters", "1")]),
			covers: Some("https://images.novelping.com/novel_80_113/"),
		}
	}
}

register_source!(
	ReadNovelFull<NovelPing>,
	ListingProvider,
	Home,
	DeepLinkHandler
);
