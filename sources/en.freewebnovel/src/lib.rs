#![no_std]
use aidoku::{
	Source,
	imports::net::{TimeUnit, set_rate_limit},
	prelude::*,
};
use readnovelfull::{Chapters, Impl, Params, ReadNovelFull, Search, Theme};

const BASE_URL: &str = "https://freewebnovel.com";

struct FreeWebNovel;

impl Impl for FreeWebNovel {
	const SORTS: &[&str] = &[
		"updated",
		"popular",
		"rating",
		"collected",
		"chapters",
		"title",
	];

	fn new() -> Self {
		// Bursts of about 15 requests get a 429.
		set_rate_limit(12, 10, TimeUnit::Seconds);
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			novel_path: "/novel/",
			html_pages: false,
			page_paths: true,
			theme: Theme::FreeWebNovel,
			chapters: Chapters::Paged,
			search: Search::Separate("search-adv?apply=1"),
			covers: None,
		}
	}
}

register_source!(
	ReadNovelFull<FreeWebNovel>,
	ListingProvider,
	Home,
	DeepLinkHandler
);
