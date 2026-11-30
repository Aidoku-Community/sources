#![no_std]
use aidoku::{Source, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://s2read.com";

struct S2Read;

impl Impl for S2Read {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			ranked_charts: true,
			// Every synopsis ends with the site's own genre-search link and tag paragraph.
			details_description_paragraph_selector:
				"p:not(:has(a[href*='m_orderby'])):not(:has(a[href*='/manga-tag/']))".into(),
			use_load_more_request: LoadMoreStrategy::Never,
			..Default::default()
		}
	}
}

register_source!(
	Madara<S2Read>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
