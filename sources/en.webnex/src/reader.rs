use crate::{
	helpers::{chapter_url, checked, script_cookie},
	models::{ReaderPages, reader_pages},
};
use aidoku::{
	Page, Result,
	alloc::{String, Vec},
	imports::{
		js::{WebView, WebViewUserScript},
		net::Request,
		std::sleep,
	},
	prelude::*,
};

// Runs before the site's scripts and keeps the page list once the reader has decoded it. The web
// view is never on screen, so it draws no frames, and the page starts its reader on one.
const CAPTURE_SCRIPT: &str = r#"{
	window.requestAnimationFrame = (run) => setTimeout(() => run(performance.now()), 16);
	const keep = (value) => {
		const pages = value?.pages ?? value;
		if (Array.isArray(pages) && pages.length && pages.every((page) => /^(https:\/\/|\/api\/image\/)/.test(page)))
			window.__aidokuPages ??= JSON.stringify(pages);
		return value;
	};
	const parse = JSON.parse;
	JSON.parse = function () {
		return keep(parse.apply(this, arguments));
	};
	const json = Response.prototype.json;
	Response.prototype.json = function () {
		return json.call(this).then(keep);
	};
}"#;

pub fn pages(chapter_key: &str) -> Result<Vec<Page>> {
	let urls = match listed_pages(chapter_key)? {
		Some(urls) => urls,
		None => captured_pages(chapter_key)?,
	};
	reader_pages(urls)
}

// `None` when the cookie or the list no longer works the way this source expects.
fn listed_pages(chapter_key: &str) -> Result<Option<Vec<String>>> {
	let url = chapter_url(chapter_key);
	// The page list needs the cookie this script writes, and both need the chapter as referer.
	let response = Request::get(format!("{url}/open"))?
		.header("Referer", &url)
		.send()?;
	if !matches!(response.status_code(), 403 | 404) {
		checked(&response)?;
	}
	let Some(cookie) = script_cookie(&response.get_string()?) else {
		return Ok(None);
	};
	let response = Request::get(format!("{url}/pages?f=3"))?
		.header("Cookie", &cookie)
		.header("Referer", &url)
		.send()?;
	match response.status_code() {
		403 => return Ok(None),
		404 => bail!("Webnex has no pages for this chapter"),
		_ => checked(&response)?,
	}
	let Ok(list) = response.get_json_owned::<ReaderPages>() else {
		return Ok(None);
	};
	list.into_urls(&format!("/read/{chapter_key}"))
}

fn captured_pages(chapter_key: &str) -> Result<Vec<String>> {
	let view = WebView::new();
	view.add_user_script(WebViewUserScript {
		source: CAPTURE_SCRIPT.into(),
		for_main_frame_only: true,
		..Default::default()
	})?;
	// The blocking load never returns if the navigation fails; the poll has a deadline.
	view.load(Request::get(chapter_url(chapter_key))?)?;
	for _ in 0..20 {
		// An eval can fail while the page is busy.
		if let Ok(pages) = view.eval("window.__aidokuPages ?? 'pending'")
			&& pages != "pending"
		{
			return Ok(serde_json::from_str(&pages)?);
		}
		sleep(1);
	}
	bail!("Webnex may have changed how it opens chapters")
}
