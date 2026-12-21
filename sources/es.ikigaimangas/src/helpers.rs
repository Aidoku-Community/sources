use aidoku::{
	Listing, Result,
	alloc::{String, Vec},
	imports::{html::Document, net::Request},
	prelude::*,
};

/// Fallback when the domain can't be detected and none is set in settings.
pub const DEFAULT_BASE_URL: &str = "https://visualikigai.cmpunjabrashancard.pk";

/// Ikigai's landing page, whose "Ir al sitio" button opens the current domain.
const DOMAIN_FINDER_URL: &str = "https://ikigaimangas.com";

/// The `status` id of "Completa" in `/series/`.
pub const COMPLETED_STATUS: &str = "906409532796731395";

/// Splits an absolute or relative url into its path segments.
pub fn path_segments(url: &str) -> Vec<&str> {
	let url = url.split(['?', '#']).next().unwrap_or_default();
	let path = match url.split_once("://") {
		Some((_, rest)) => rest
			.split_once('/')
			.map(|(_, path)| path)
			.unwrap_or_default(),
		None => url,
	};
	path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Manga keys are the series slug, from `/series/{slug}/`.
pub fn manga_key(url: &str) -> Option<String> {
	match path_segments(url).as_slice() {
		["series", slug] => Some((*slug).into()),
		_ => None,
	}
}

pub fn manga_url(base_url: &str, key: &str) -> String {
	format!("{base_url}/series/{key}/")
}

/// Chapter keys are the chapter id, from `/capitulo/{id}/`.
pub fn chapter_key(url: &str) -> Option<String> {
	match path_segments(url).as_slice() {
		["capitulo", id] => Some((*id).into()),
		_ => None,
	}
}

/// The site redirects this to the chapter on its reader domain.
pub fn chapter_url(base_url: &str, key: &str) -> String {
	format!("{base_url}/capitulo/{key}/")
}

pub fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	}
}

/// A request with the site's adult mode on. Without it, chapters of adult
/// series have no pages.
pub fn request(url: &str) -> Result<Request> {
	Ok(Request::get(url)?.header("Cookie", "is-adult-enabled=true"))
}

pub fn fetch_html(url: &str) -> Result<Document> {
	Ok(request(url)?.html()?)
}

/// Follows the same steps as the keiyoushi extension: the "Ir al sitio" button
/// of the landing page runs a script that opens the site, and that url
/// redirects to the current domain.
pub fn detect_base_url() -> Option<String> {
	let handler = Request::get(DOMAIN_FINDER_URL)
		.ok()?
		.html()
		.ok()?
		.select_first("button[aria-label^='Ir al sitio']")?
		.attr("on:click")?;
	// The handler looks like `q-CA3XLgLw.js#s_x0mw8zYbGq0`.
	let script = handler.split('#').next()?;
	let code = Request::get(format!("{DOMAIN_FINDER_URL}/build/{script}"))
		.ok()?
		.string()
		.ok()?;
	let (_, rest) = code.split_once("\"https://")?;
	let url = format!("https://{}", rest.split('"').next()?);
	let final_url = Request::head(&url).ok()?.send().ok()?.get_url()?;

	let (scheme, rest) = final_url.split_once("://")?;
	let host = rest.split('/').next().filter(|host| !host.is_empty())?;
	Some(format!("{scheme}://{host}"))
}
