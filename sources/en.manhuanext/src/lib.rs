#![no_std]
use aidoku::{Source, Viewer, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://manhuanext.com";

struct ManhuaNext;

impl Impl for ManhuaNext {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			ranked_charts: true,
			use_new_chapter_endpoint: true,
			default_viewer: Viewer::Webtoon,
			use_load_more_request: LoadMoreStrategy::Never,
			..Default::default()
		}
	}
}

register_source!(
	Madara<ManhuaNext>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
