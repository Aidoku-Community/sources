#![no_std]
use aidoku::{Source, prelude::*};
use readnovelfull::{Chapters, Impl, Params, ReadNovelFull, Search, Theme};

const BASE_URL: &str = "https://novelfull.net";

struct NovelFull;

impl Impl for NovelFull {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			novel_path: "/",
			html_pages: true,
			page_paths: false,
			theme: Theme::FreeWebNovel,
			chapters: Chapters::Options,
			search: Search::Genres("latest-release-novel"),
			covers: None,
		}
	}
}

register_source!(
	ReadNovelFull<NovelFull>,
	ListingProvider,
	Home,
	DeepLinkHandler
);
