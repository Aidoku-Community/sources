#![no_std]
use aidoku::{ContentRating, Source, alloc::vec, prelude::*};
use heancms::{Feed::Api, HeanCms, Impl, Params, Row};

struct OmegaScans;

impl Impl for OmegaScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://omegascans.org",
			api_url: "https://api.omegascans.org",
			sorts: &[
				("latest", "desc"),
				("created_at", "desc"),
				("total_views", "desc"),
				("rating", "desc"),
				("title", "desc"),
			],
			// The site leaves its partners' series out of these rows
			home_rows: vec![
				Row::banners(Api("/banners")),
				Row::scroller(
					"New Series",
					Api("/query?perPage=20&orderBy=created_at&partner=false#/data"),
				),
				Row::updates(
					"Latest Comic Updates",
					Api("/query?series_type=Comic&perPage=20&orderBy=latest&partner=false#/data"),
				)
				.opens("Comic"),
				Row::scroller("Trending This Week", Api("/trending?type=weekly")),
				Row::updates(
					"Latest Novel Updates",
					Api("/query?series_type=Novel&perPage=20&orderBy=latest#/data"),
				)
				.opens("Novel"),
			],
			resize_covers: true,
			content_rating: Some(ContentRating::NSFW),
			..Default::default()
		}
	}
}

register_source!(HeanCms<OmegaScans>, Home, ListingProvider, DeepLinkHandler);
