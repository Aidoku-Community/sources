#![no_std]
use aidoku::{
	Result, Source,
	alloc::{String, vec},
	imports::{
		js::{WebView, WebViewUserScript},
		net::Request,
		std::sleep,
	},
	prelude::*,
};
use heancms::{
	Feed::{Api, Page, Untitled},
	HeanCms, Impl, Params, Row,
};

// The web view is never on screen, so it draws no frames for the page to wait on
const FRAMES_SCRIPT: &str = r#"{
	window.requestAnimationFrame = (run) => setTimeout(() => run(performance.now()), 16);
}"#;

struct LuaComic;

impl Impl for LuaComic {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://luacomic.org",
			api_url: "https://api.luacomic.org",
			sorts: &[
				("latest", "desc"),
				("created_at", "desc"),
				("total_views", "desc"),
				("bookmarks", "desc"),
				("rating", "desc"),
				("title", "desc"),
			],
			home_rows: vec![
				Row::banners(Untitled(&["banners"])),
				Row::big_scroller("Featured", Untitled(&["series"])),
				Row::scroller("Popular Today", Page(&["all"])),
				Row::scroller("Most Followers", Page(&["series"])),
				Row::updates("Latest Updates", Page(&["comics", "novels"])).opens("latest"),
				Row::scroller("New Series", Page(&["series"])),
				Row::big_scroller("Editor's Choice", Page(&["series"])),
				Row::scroller("Recently Completed", Page(&["series"])),
				Row::scroller("Trending This Week", Api("/trending?type=weekly")),
			],
			// Adult, Smut and R-18
			adult_tags: Some("341,342,352"),
			..Default::default()
		}
	}

	// The API sends novels encrypted
	fn get_rendered_text(&self, url: &str) -> Result<String> {
		let view = WebView::new();
		view.add_user_script(WebViewUserScript {
			source: FRAMES_SCRIPT.into(),
			for_main_frame_only: true,
			..Default::default()
		})?;
		// The blocking load never returns if the navigation fails
		view.load(Request::get(url)?)?;
		for _ in 0..20 {
			// An eval can fail while the page is busy
			if let Ok(html) = view.eval(
				"document.querySelector('#reader-container [data-reader-line]')?.closest('#reader-container').innerHTML ?? 'pending'",
			) && html != "pending"
			{
				return Ok(html);
			}
			sleep(1);
		}
		bail!("Lua Comic took too long to open this chapter");
	}
}

register_source!(HeanCms<LuaComic>, Home, ListingProvider, DeepLinkHandler);
