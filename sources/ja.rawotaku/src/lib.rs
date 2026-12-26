#![no_std]
use aidoku::{
	HomeComponent, HomeComponentValue, HomeLayout, Listing, Manga, Result, Source,
	alloc::{Vec, borrow::Cow},
	imports::net::Request,
	prelude::*,
};
use mangareader::{Impl, MangaReader, Params, parser};

const BASE_URL: &str = "https://rawotaku.com";
// some chapters ship as one tall jpeg; a page stands about 1.42 times its width here
const PAGE_ASPECT: f32 = 1.42;

struct RawOtaku;

impl Impl for RawOtaku {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			search_path: "".into(),
			search_param: "q".into(),
			page_param: "p".into(),
			get_chapter_selector: || "#ja-chaps > li".into(),
			get_chapter_language: |_| "ja".into(),
			// chapter names only ever repeat the number
			has_chapter_titles: false,
			get_page_url_path: |chapter_id| format!("/json/chapter?id={chapter_id}&mode=vertical"),
			set_default_filters: |query_params| {
				query_params.set("type", Some("all"));
				query_params.set("status", Some("all"));
				query_params.set("language", Some("all"));
				query_params.set("sort", Some("default"));
			},
			stacked_page_ratio: Some(PAGE_ASPECT),
			..Default::default()
		}
	}

	fn get_sort_id(&self, index: i32) -> Cow<'static, str> {
		match index {
			0 => "default",
			1 => "latest-updated",
			2 => "most-viewed",
			3 => "title-az",
			4 => "title-za",
			_ => "default",
		}
		.into()
	}

	// the site's own home page is empty, so this one is put together from the listings
	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		const LISTINGS: [(&str, &str); 3] = [
			("latest-updated", "最新の更新"),
			("most-viewed", "最も見られました"),
			("new-release", "新作リリース"),
		];

		let requests = LISTINGS
			.iter()
			.map(|(id, _)| Ok(Request::get(format!("{BASE_URL}/{id}/"))?))
			.collect::<Result<Vec<_>>>()?;
		let components = LISTINGS
			.into_iter()
			.zip(Request::send_all(requests))
			.map(|((id, name), response)| {
				let html = response?.get_html()?;
				let entries = parser::parse_manga_list(&html, &params.base_url)
					.into_iter()
					.map(Manga::into);
				let listing = Some(Listing {
					id: id.into(),
					name: name.into(),
					..Default::default()
				});
				Ok(HomeComponent {
					title: Some(name.into()),
					value: if id == "most-viewed" {
						HomeComponentValue::MangaList {
							ranking: true,
							page_size: Some(5),
							entries: entries.take(20).collect(),
							listing,
						}
					} else {
						HomeComponentValue::Scroller {
							entries: entries.collect(),
							listing,
						}
					},
					..Default::default()
				})
			})
			.collect::<Result<Vec<_>>>()?;
		Ok(HomeLayout { components })
	}
}

register_source!(
	MangaReader<RawOtaku>,
	ListingProvider,
	Home,
	ImageRequestProvider,
	PageImageProcessor,
	DeepLinkHandler
);

#[cfg(test)]
mod test;
