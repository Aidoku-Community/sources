use crate::{LoadMoreStrategy, Params};
use aidoku::{Viewer, prelude::*};

// A Madara-styled clone, not WordPress: it sorts with `orderby`, pages with `?page=N` and pages
// a query-less browse only through its `/manga` archive.
pub fn params(base_url: &'static str) -> Params {
	Params {
		base_url: base_url.into(),
		next_page_selector: "ul.pagination > li:last-child:not(.disabled) > a[href]".into(),
		order_parameter: "orderby".into(),
		search_page: |page| {
			if page == 1 {
				"".into()
			} else {
				format!("?page={page}").into()
			}
		},
		browse_path: "manga".into(),
		default_viewer: Viewer::Webtoon,
		use_load_more_request: LoadMoreStrategy::Never,
		..Default::default()
	}
}
