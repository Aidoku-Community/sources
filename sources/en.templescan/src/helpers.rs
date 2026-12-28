use crate::{
	BASE_URL,
	models::{ChapterPage, Comic, ReaderPages},
	rsc::{decode, extract, resolve},
	settings,
};
use aidoku::{
	Chapter, Manga, Page, PageContent, Result, Viewer,
	alloc::{String, Vec, collections::BTreeSet, vec},
	helpers::{string::PlainText, uri::QueryParameters},
	imports::{
		html::{Document, Element, Html, Kind},
		net::Request,
	},
	prelude::*,
};

// The site redirects its novels from here to `/novel/`.
pub fn series_url(key: &str) -> String {
	format!("{BASE_URL}/comic/{key}")
}

// The site refuses requests without the headers a browser sends when it opens a page.
fn request(url: &str) -> Result<Request> {
	Ok(Request::get(url)?
		.header("Referer", &format!("{BASE_URL}/"))
		.header(
			"Accept",
			"text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
		)
		.header("Sec-Fetch-Dest", "document")
		.header("Sec-Fetch-Mode", "navigate")
		.header("Sec-Fetch-Site", "none"))
}

pub fn fetch(url: &str) -> Result<Document> {
	let response = request(url)?.send()?;
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("Temple Scan answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn catalogue() -> Result<Vec<Comic>> {
	let flight = decode(&fetch(&format!("{BASE_URL}/comics"))?);
	extract(&flight, r#""_d":"#).ok_or_else(|| error!("Temple Scan sent no series list"))
}

pub fn novels(qs: &QueryParameters) -> Result<Vec<Comic>> {
	let flight = decode(&fetch(&format!("{BASE_URL}/novels?{qs}"))?);
	Ok(extract(&flight, r#""series":"#).unwrap_or_default())
}

pub fn details(page: &Document) -> Result<Manga> {
	let flight = decode(page);
	let mut comic: Comic = extract(&flight, r#""_s":"#)
		.ok_or_else(|| error!("Temple Scan sent no details for this series"))?;
	let description = comic
		.description
		.take()
		.and_then(|text| resolve(&flight, text))
		.map(|text| markdown(&text))
		.filter(|text| !text.is_empty());
	let mut seen = BTreeSet::new();
	let author = comic.author.take().unwrap_or_default();
	let authors: Vec<String> = author
		.split([',', '/', '|'])
		.map(str::trim)
		.filter(|name| !name.is_empty() && seen.insert(*name))
		.map(Into::into)
		.collect();
	let mut tags: Vec<String> = comic.tags().map(Into::into).collect();
	tags.sort_unstable();
	Ok(Manga {
		authors: (!authors.is_empty()).then_some(authors),
		description,
		tags: Some(tags),
		viewer: if comic.series_type == "Novel" {
			Viewer::Unknown
		} else {
			Viewer::Webtoon
		},
		..comic.into()
	})
}

// Synopses are plain text or HTML, and novel chapters are HTML.
fn markdown(html: &str) -> String {
	let wrapped;
	let html = if html.contains("<p") {
		html
	} else {
		wrapped = format!("<p>{}</p>", html.replace('\n', "</p><p>"));
		&wrapped
	};
	Html::parse_fragment(html)
		.ok()
		.and_then(|document| document.select("p"))
		.into_iter()
		.flatten()
		.map(|paragraph| {
			let mut text = String::new();
			inline(&paragraph, &mut text);
			text.trim().into()
		})
		.filter(|text: &String| !text.is_empty())
		.collect::<Vec<_>>()
		.join("\n\n")
}

// Text nodes come only from `child_nodes` and elements only from `children`, so they are walked
// together. Markers wrap the trimmed text, since `* word *` isn't emphasis.
fn inline(element: &Element, output: &mut String) {
	let mut children = element.children();
	for node in element.child_nodes() {
		match node.kind() {
			Kind::TextNode => output.extend(node.text().map(|text| text.escape_markdown())),
			Kind::Element => {
				let Some(child) = children.next() else {
					continue;
				};
				let marker = match child.tag_name().as_deref() {
					Some("br") => {
						output.push_str("  \n");
						continue;
					}
					Some("strong") => "**",
					Some("em") => "*",
					_ => "",
				};
				let mut inner = String::new();
				inline(&child, &mut inner);
				let text = inner.trim();
				if text.is_empty() {
					output.push_str(&inner);
					continue;
				}
				let start = inner.len() - inner.trim_start().len();
				output.push_str(&inner[..start]);
				output.push_str(marker);
				output.push_str(text);
				output.push_str(marker);
				output.push_str(&inner[start + text.len()..]);
			}
			_ => {}
		}
	}
}

pub fn chapters(key: &str) -> Result<Vec<Chapter>> {
	let show_locked = settings::show_locked_chapters();
	let mut chapters = Vec::new();
	let mut cursor = None;
	loop {
		let mut qs = QueryParameters::new();
		qs.push_encoded("take", Some("200"));
		if cursor.is_some() {
			qs.push("cursor", cursor.as_deref());
		}
		let page: ChapterPage =
			request(&format!("{BASE_URL}/api/comic/{key}/chapters?{qs}"))?.json_owned()?;
		chapters.extend(
			page.data
				.into_iter()
				.map(Chapter::from)
				.filter(|chapter| show_locked || !chapter.locked)
				.map(|chapter| Chapter {
					url: Some(format!("{}/{}", series_url(key), chapter.key)),
					..chapter
				}),
		);
		cursor = page.pagination.next_cursor;
		if cursor.is_none() {
			return Ok(chapters);
		}
	}
}

pub fn pages(manga_key: &str, chapter_key: &str) -> Result<Vec<Page>> {
	let page = fetch(&format!("{}/{chapter_key}", series_url(manga_key)))?;
	if let Some(prose) = page.select_first("article.novel-prose") {
		return Ok(vec![Page {
			content: PageContent::text(markdown(&prose.html().unwrap_or_default())),
			..Default::default()
		}]);
	}
	let token: String = extract(&decode(&page), r#""token":"#)
		.ok_or_else(|| error!("Temple Scan sent no pages; the chapter may be early access"))?;
	let mut qs = QueryParameters::new();
	qs.push("t", Some(&token));
	let reader: ReaderPages =
		request(&format!("{BASE_URL}/api/chapter-images?{qs}"))?.json_owned()?;
	Ok(reader
		.images
		.into_iter()
		.map(|url| Page {
			content: PageContent::url(url),
			..Default::default()
		})
		.collect())
}

pub fn parse_comic_url(url: &str) -> Option<(String, Option<String>)> {
	let path = url.strip_prefix(BASE_URL)?;
	let mut parts = path
		.strip_prefix("/comic/")
		.or_else(|| path.strip_prefix("/novel/"))?
		.split(['/', '?', '#']);
	let mut next = || parts.next().filter(|part| !part.is_empty()).map(Into::into);
	Some((next()?, next()))
}
