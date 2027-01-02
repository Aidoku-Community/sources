#![no_std]
use aidoku::{
	Chapter, ImageResponse, Manga, Page, PageContext, Result, Source,
	alloc::{Vec, vec},
	imports::canvas::ImageRef,
	prelude::*,
};
use heancms::{Feed::Api, HeanCms, Impl, Params, Row, SeriesChapter};

mod models;
mod reader;

use reader::Tiles;

struct WeTriedTls;

impl Impl for WeTriedTls {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://wetriedtls.com",
			api_url: "https://api.wetriedtls.com",
			sorts: &[
				("created_at", "desc"),
				("latest", "desc"),
				("total_views", "desc"),
				("title", "asc"),
				("chapters_desc", "desc"),
				("chapters_asc", "desc"),
			],
			home_rows: vec![
				Row::scroller("Featured", Api("/new")),
				Row::scroller("Comics", Api("/latest?series_type=Comic#/data")).opens("Comic"),
				Row::ranking("Top Ongoing (Week)", Api("/rankings#/ongoing/weekly")),
				Row::scroller("Top New", Api("/rankings#/new")),
				Row::scroller("Top Completed (All Time)", Api("/rankings#/completed/all")),
				Row::updates("Latest Updates", Api("/latest?perPage=24#/data")).opens("latest"),
				Row::scroller("Sty Approved", Api("/collections/sty-approved#/series")),
				Row::scroller(
					"Award-Winning Novels",
					Api("/collections/award-winning-novels#/series"),
				),
			],
			// Covers are up to 2 MB
			resize_covers: true,
			..Default::default()
		}
	}

	fn get_chapters(&self, params: &Params, slug: &str) -> Result<Vec<SeriesChapter>> {
		reader::chapters(params, slug)
	}

	fn get_page_list(&self, params: &Params, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		reader::pages(params, &manga.key, &chapter.key)
	}

	fn process_page_image(
		&self,
		_params: &Params,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		Ok(match context.as_ref().and_then(Tiles::from_context) {
			Some(tiles) => tiles.unscramble(&response.image),
			None => response.image,
		})
	}
}

register_source!(
	HeanCms<WeTriedTls>,
	Home,
	ListingProvider,
	PageImageProcessor,
	DeepLinkHandler
);
