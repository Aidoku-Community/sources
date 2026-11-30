#![no_std]
use aidoku::{Source, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://ksgroupscans.com";

struct KsGroupScans;

impl Impl for KsGroupScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			use_new_chapter_endpoint: true,
			use_load_more_request: LoadMoreStrategy::Never,
			..Default::default()
		}
	}
}

register_source!(
	Madara<KsGroupScans>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
