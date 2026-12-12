use crate::{
	api::{BASE_URL, json_request, parse},
	models::ChapterList,
};
use aidoku::{
	Page, PageContent, Result,
	alloc::{Vec, format},
	imports::canvas::{Canvas, ImageRef, Rect},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::STANDARD};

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
