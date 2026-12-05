#![no_std]
use aidoku::{Source, prelude::*};
use keyoapp::{Feed, ImplV2, KeyoappV2, Layout, Params};

const BASE_URL: &str = "https://genztoons.net";

struct GenzToon;

impl ImplV2 for GenzToon {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			home_rows: &[
				("Featured Series", Feed::Heading, Layout::Big),
				("Trending Now", Feed::Heading, Layout::Row),
				// Today's ranking can be empty while the month has results
				(
					"Most Reviewed Series",
					Feed::Page("/?_most_reviewed=1&range=monthly"),
					Layout::Row,
				),
				(
					"Recently Updated Comics",
					Feed::Under("Recently Updated"),
					Layout::Chapters,
				),
				("Editor's Choice", Feed::Heading, Layout::Row),
				("Newly Added Series", Feed::Heading, Layout::Big),
				("Novels", Feed::Heading, Layout::Row),
				(
					"Recently Updated Novels",
					Feed::Page("/recently-updated?type=novel"),
					Layout::Chapters,
				),
			],
			..Default::default()
		}
	}
}

register_source!(KeyoappV2<GenzToon>, Home, DeepLinkHandler);
