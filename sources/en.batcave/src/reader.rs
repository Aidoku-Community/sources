//! Chapter pages: asked for directly, with the website's own reader as the fallback.

use crate::{
	BASE_URL, REFERER, helpers,
	models::{PageList, PageReply},
	parsing,
};
use aidoku::{
	Result,
	alloc::{String, Vec},
	helpers::uri::encode_uri_component,
	imports::{
		js::WebView,
		net::Request,
		std::{current_date, sleep},
	},
	prelude::*,
};
use sha2::{Digest, Sha256};

// Short, so a blocked request doesn't hold up the web view for long.
const TIMEOUT: f64 = 8.0;
// An 11-bit puzzle takes about 2,000 tries and a 14-bit one about 16,000.
const PUZZLE_LIMIT: u32 = 1 << 18;

pub fn page_list(chapter_key: &str) -> Result<Vec<String>> {
	direct(chapter_key).or_else(|_| web_view(chapter_key))
}

/// Reads the reader page and answers its puzzle, without running the page.
fn direct(chapter_key: &str) -> Result<Vec<String>> {
	let (news_id, chapter_id) = chapter_key
		.strip_prefix("/reader/")
		.and_then(|path| path.split_once('/'))
		.ok_or(error!("Invalid chapter"))?;
	let url = format!("{BASE_URL}{chapter_key}");
	let html = helpers::prepare(Request::get(url)?.timeout(TIMEOUT)).string()?;
	// Parse one JSON value and ignore the script that follows it.
	let Some(Ok(data)) = html.split_once("window.__DATA__ = ").and_then(|(_, json)| {
		serde_json::Deserializer::from_str(json)
			.into_iter::<PageList>()
			.next()
	}) else {
		bail!("Reader page had no data")
	};
	// Page one is always embedded, so a one-page issue needs nothing more.
	if data.pages == Some(1) {
		return parsing::page_urls(data.images, data.pages)
			.ok_or(error!("Reader page had no image"));
	}
	let key = data
		.rk
		.filter(|key| !key.is_empty())
		.ok_or(error!("Reader page had no key"))?;

	let mode = if data.rp.as_deref() == Some("e") {
		"e"
	} else {
		"r"
	};
	let nonce: String = Sha256::digest(format!("{key}|{chapter_id}|{}", current_date()))
		.iter()
		.take(8)
		.map(|byte| format!("{byte:02x}"))
		.collect();
	// The leading zero bits the site asks for, bounded as its reader bounds them.
	let bits = data.rv.map_or(11, |bits| bits.clamp(8, 14));
	let prefix = format!("{key}|{nonce}|{mode}|");
	let solution = (0..PUZZLE_LIMIT)
		.find(|counter| {
			let digest = Sha256::digest(format!("{prefix}{counter}"));
			u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]).leading_zeros() >= bits
		})
		.ok_or(error!("Could not solve the reader puzzle"))?;

	let body = format!(
		"news_id={news_id}&chapter_id={chapter_id}&rk={}&rn={nonce}&rs={solution}&rp={mode}&hydrate=1",
		encode_uri_component(&key)
	);
	let api = format!("{BASE_URL}/engine/ajax/controller.php?mod=api&action=reader/getChapterData");
	// Without Sec-Fetch-Site, BatCave answers with grey pages.
	let reply: PageReply = helpers::prepare(Request::post(api)?.timeout(TIMEOUT))
		.header("Content-Type", "application/x-www-form-urlencoded")
		.header("Sec-Fetch-Site", "same-origin")
		.body(body)
		.json_owned()?;
	let Some(found) = reply.data.filter(|_| reply.success) else {
		bail!("BatCave refused the page request")
	};
	parsing::page_urls(found.images, found.pages.or(data.pages))
		.ok_or(error!("BatCave sent incomplete pages"))
}

/// Runs the website's reader and takes the images once it has finished.
fn web_view(chapter_key: &str) -> Result<Vec<String>> {
	let url = format!("{BASE_URL}{chapter_key}");
	let view = WebView::new();
	view.load(Request::get(&url)?.header("Referer", REFERER).timeout(20.0))?;
	// Read the completed normal reader rather than initial grey placeholders.
	for _ in 0..20 {
		if let Ok(json) = view.eval(include_str!("reader.js"))
			&& let Ok(found) = serde_json::from_str::<PageList>(&json)
			&& let Some(urls) = parsing::page_urls(found.images, found.pages)
		{
			return Ok(urls);
		}
		sleep(1);
	}
	bail!("Reader did not load. Verify BatCave Access in source settings, then retry.")
}
