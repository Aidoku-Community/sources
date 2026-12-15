#![no_std]

mod models;

use aidoku::{HomeLayout, Result, Source, alloc::String, prelude::*};
use vinetheme::{Impl, Params, VineTheme};

const BASE_URL: &str = "https://noveldex.io";

struct NovelDex;

impl Impl for NovelDex {
	const SORTS: &[&str] = &[
		"updated", "popular", "views", "longest", "trending", "rating", "newest",
	];

	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
		}
	}

	fn decode_chapter(&self, body: &str) -> Result<String> {
		let data: models::Encryption =
			vinetheme::extract(body, &["encryptedBase64", "partialKeyHint"])?;
		data.decode(body)
	}

	fn parse_home(&self, params: &Params, body: &str) -> Result<HomeLayout> {
		Ok(vinetheme::home::reorder(
			vinetheme::home::parse(body, params)?,
			&[
				("Featured", None),
				("Top 10 in All", Some(4)),
				("Latest Novel Updates", None),
				("Popular Today", None),
				("Latest Comic Updates", None),
				("New Series", None),
			],
		))
	}
}

register_source!(
	VineTheme<NovelDex>,
	Home,
	ListingProvider,
	DynamicFilters,
	ImageRequestProvider,
	DeepLinkHandler
);
