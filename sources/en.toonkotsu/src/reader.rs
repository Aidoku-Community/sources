use crate::{
	api::{BASE_URL, json_request, parse},
	models::ChapterList,
};
use aidoku::{
	Page, PageContent, Result,
	alloc::{String, Vec, format},
	imports::{
		canvas::{Canvas, ImageRef, Rect},
		net::Request,
	},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use core::sync::atomic::{AtomicBool, Ordering};

/// The chapter list is where the site states how many pages an upload has.
pub fn pages(manga_key: &str, chapter_key: &str) -> Result<Vec<Page>> {
	let list: ChapterList =
		parse(json_request(format!("{BASE_URL}/api/chapters/{manga_key}"))?.send()?)?;
	let count = list
		.chapters
		.into_iter()
		.find(|chapter| chapter.id == chapter_key)
		.and_then(|chapter| chapter.pages)
		.ok_or_else(|| error!("This upload is no longer on Toonkotsu"))?;
	Ok((0..count)
		.map(|index| Page {
			content: PageContent::url(format!("{BASE_URL}/api/page/{chapter_key}/data/{index}")),
			..Default::default()
		})
		.collect())
}

fn tags<'a>(svg: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
	svg.split('<').skip(1).filter_map(move |tag| {
		let attributes = tag.strip_prefix(name)?;
		attributes
			.starts_with(char::is_whitespace)
			.then(|| attributes.split('>').next().unwrap_or(attributes))
	})
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
	let needle = format!(" {name}=\"");
	let start = tag.find(&needle)? + needle.len();
	tag[start..].split('"').next()
}

fn number(tag: &str, name: &str) -> f32 {
	attribute(tag, name)
		.and_then(|value| value.parse().ok())
		.unwrap_or_default()
}

fn href(tag: &str) -> Option<&str> {
	attribute(tag, "href").or_else(|| attribute(tag, "xlink:href"))
}

/// A tall page comes as an SVG of stacked image slices. Each slice has shifted copies that
/// only show in the gaps between slices, so they are drawn first.
pub fn stitch(data: &[u8]) -> Result<ImageRef> {
	let svg = core::str::from_utf8(data).map_err(|_| error!("Couldn't read this page"))?;
	let page = tags(svg, "svg")
		.next()
		.ok_or_else(|| error!("Couldn't read this page"))?;
	let mut canvas = Canvas::new(number(page, "width"), number(page, "height"));
	let copies: Vec<(&str, f32)> = tags(svg, "use")
		.filter_map(|copy| Some((href(copy)?.strip_prefix('#')?, number(copy, "y"))))
		.collect();
	for slice in tags(svg, "image") {
		let encoded = href(slice)
			.and_then(|href| href.split_once("base64,"))
			.ok_or_else(|| error!("Couldn't read this page"))?
			.1;
		let image = ImageRef::new(
			&STANDARD
				.decode(encoded)
				.map_err(|_| error!("Couldn't read this page"))?,
		);
		let id = attribute(slice, "id");
		let (x, y) = (number(slice, "x"), number(slice, "y"));
		let (width, height) = (number(slice, "width"), number(slice, "height"));
		for (_, offset) in copies.iter().filter(|(copy, _)| Some(*copy) == id) {
			canvas.draw_image(&image, Rect::new(x, y + offset, width, height));
		}
		canvas.draw_image(&image, Rect::new(x, y, width, height));
	}
	Ok(canvas.get_image())
}

/// Whether a page is an SVG document, as a tall one is.
pub fn is_svg(data: &[u8]) -> bool {
	let start = data
		.iter()
		.position(|byte| !byte.is_ascii_whitespace())
		.unwrap_or(data.len());
	data[start..].starts_with(b"<svg") || data[start..].starts_with(b"<?xml")
}

/// Set once a page could only be had by asking the site directly, as on a network that cannot
/// reach its CDN; later pages then skip the CDN rather than each failing on it first.
static DIRECT: AtomicBool = AtomicBool::new(false);

/// A page asked with `r`, which the site answers itself instead of redirecting to its CDN.
fn direct(url: &str) -> String {
	if url.contains("r=") {
		url.into()
	} else {
		let separator = if url.contains('?') { '&' } else { '?' };
		format!("{url}{separator}r=1")
	}
}

/// Where an image is asked for: a page skips the CDN once it has failed this session, while
/// covers and thumbnails keep their own address.
pub fn page_url(url: String) -> String {
	if DIRECT.load(Ordering::Relaxed)
		&& url
			.strip_prefix(BASE_URL)
			.is_some_and(|path| path.starts_with("/api/page/"))
	{
		direct(&url)
	} else {
		url
	}
}

/// A page asked of the site again with `r`, as its reader retries one its CDN failed to send.
pub fn retry(url: &str) -> Result<ImageRef> {
	let response = Request::get(direct(url))?
		.header("Referer", &format!("{BASE_URL}/"))
		.send()?;
	if response.status_code() >= 400 {
		bail!("This page is no longer on Toonkotsu");
	}
	DIRECT.store(true, Ordering::Relaxed);
	let data = response.get_data()?;
	if is_svg(&data) {
		stitch(&data)
	} else {
		Ok(ImageRef::new(&data))
	}
}
