use crate::{Chapters, Params, Theme, markdown};
use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaStatus, Result,
	alloc::{String, Vec, format, string::ToString},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element, ElementList},
		net::Request,
	},
	prelude::*,
};

// The most chapters a novel page lists; larger sizes clamp to it.
const CHAPTERS_PER_PAGE: usize = 200;

pub fn html(url: &str) -> Result<Document> {
	let response = Request::get(url)?.send()?;
	match response.status_code() {
		200..=299 => Ok(response.get_html()?),
		status => bail!("The site answered {status}"),
	}
}

// Filter ids are the site's own parameters: an exclusion goes in `{id}_exclude`, and a range's id
// names its lower and upper parameters as `from,to`.
pub fn push_filters<'a>(
	query: &mut QueryParameters,
	filters: &'a [FilterValue],
	sorts: &[&str],
) -> Vec<&'a str> {
	let mut set = Vec::new();
	for filter in filters {
		match filter {
			FilterValue::Sort { id, index, .. } => {
				if let Some(sort) = usize::try_from(*index).ok().and_then(|i| sorts.get(i)) {
					query.push_encoded(id, Some(sort));
					set.push(id.as_str());
				}
			}
			FilterValue::Select { id, value } if !value.is_empty() => {
				query.push_encoded(id, Some(value));
				set.push(id.as_str());
			}
			FilterValue::Text { id, value } if !value.is_empty() => {
				query.push(id, Some(value));
				set.push(id.as_str());
			}
			FilterValue::Range { id, from, to } => {
				let Some((from_id, to_id)) = id.split_once(',') else {
					continue;
				};
				for (name, bound) in [(from_id, from), (to_id, to)] {
					if let Some(bound) = bound {
						query.push_encoded(name, Some(&(*bound as i64).to_string()));
						set.push(name);
					}
				}
			}
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} => {
				for value in included {
					query.push(id, Some(value));
				}
				for value in excluded {
					query.push(&format!("{id}_exclude"), Some(value));
				}
			}
			_ => {}
		}
	}
	set
}

fn suffix(params: &Params) -> &'static str {
	if params.html_pages { ".html" } else { "" }
}

pub fn novel_url(params: &Params, slug: &str) -> String {
	format!(
		"{}{}{slug}{}",
		params.base_url,
		params.novel_path,
		suffix(params)
	)
}

pub fn chapter_url(params: &Params, slug: &str, chapter: &str) -> String {
	format!(
		"{}{}{slug}/{chapter}{}",
		params.base_url,
		params.novel_path,
		suffix(params)
	)
}

pub fn list_url(params: &Params, path: &str, page: i32) -> String {
	match page {
		1 => format!("{}/{path}", params.base_url),
		_ if params.page_paths => format!("{}/{path}/{page}", params.base_url),
		// List paths are listing ids and genre pages, which carry no query.
		_ => format!("{}/{path}?page={page}", params.base_url),
	}
}

pub fn link_keys(params: &Params, url: &str) -> Option<(String, Option<String>)> {
	let path = url
		.strip_prefix(&*params.base_url)?
		.split(['?', '#'])
		.next()?;
	let path = path.strip_prefix(params.novel_path)?;
	let path = if params.html_pages {
		path.strip_suffix(".html")?
	} else {
		path.trim_end_matches('/')
	};
	let (slug, chapter) = match path.split_once('/') {
		Some((slug, chapter)) => (slug, Some(chapter)),
		None => (path, None),
	};
	if slug.is_empty() || chapter.is_some_and(|c| c.is_empty() || c.contains('/')) {
		return None;
	}
	Some((slug.into(), chapter.map(Into::into)))
}

pub fn novel_key(params: &Params, url: &str) -> Option<String> {
	match link_keys(params, url)? {
		(key, None) => Some(key),
		_ => None,
	}
}

// List covers are a size down: `1234ss.jpg` for `1234s.jpg`.
pub fn cover(url: String) -> String {
	match url.strip_suffix("ss.jpg") {
		Some(stem) if stem.ends_with(|c: char| c.is_ascii_digit()) => format!("{stem}s.jpg"),
		_ => url,
	}
}

pub fn fallback_cover(params: &Params, key: &str) -> Option<String> {
	params.covers.map(|covers| format!("{covers}{key}.jpg"))
}

pub fn styled_cards(params: &Params, items: Option<ElementList>) -> Vec<Manga> {
	items
		.into_iter()
		.flatten()
		.filter_map(|item| {
			let link = item.select_first("h3.tit a")?;
			Some(Manga {
				key: novel_key(params, &link.attr("abs:href")?)?,
				title: link.text()?,
				cover: item
					.select_first(".pic img")
					.and_then(|img| img.attr("abs:src"))
					.map(cover),
				..Default::default()
			})
		})
		.collect()
}

fn ancestor(element: &Element, class: &str) -> Option<Element> {
	let mut node = element.parent();
	while let Some(element) = node {
		if element.has_class(class) {
			return Some(element);
		}
		node = element.parent();
	}
	None
}

pub fn row_cards(params: &Params, links: Option<ElementList>) -> Vec<Manga> {
	links
		.into_iter()
		.flatten()
		.filter_map(|link| {
			Some(Manga {
				key: novel_key(params, &link.attr("abs:href")?)?,
				title: link.attr("title").or_else(|| link.text())?,
				cover: ancestor(&link, "row")
					.and_then(|row| row.select_first("img.cover"))
					.and_then(|img| img.attr("abs:src")),
				..Default::default()
			})
		})
		.collect()
}

pub fn cards(params: &Params, html: &Document) -> Vec<Manga> {
	match params.theme {
		Theme::FreeWebNovel => styled_cards(params, html.select("div.li-row div.li")),
		Theme::ReadNovelFull => row_cards(params, html.select("h3.novel-title a")),
	}
}

pub fn has_next_page(params: &Params, html: &Document) -> bool {
	html.select_first(match params.theme {
		Theme::FreeWebNovel => ".jump-pc strong + a[href]",
		Theme::ReadNovelFull => "ul.pagination li.next:not(.disabled)",
	})
	.is_some()
}

pub fn chapter_name(name: &str) -> (Option<f32>, Option<String>) {
	let name = name.trim();
	let whole = (!name.is_empty()).then(|| name.to_string());
	let Some(rest) = name.strip_prefix("Chapter").map(str::trim_start) else {
		return (None, whole);
	};
	let end = rest
		.find(|c: char| !c.is_ascii_digit() && c != '.')
		.unwrap_or(rest.len());
	let Ok(number) = rest[..end].trim_end_matches('.').parse() else {
		return (None, whole);
	};
	let title = rest[end..]
		.trim_start()
		.trim_start_matches([':', '-'])
		.trim();
	(Some(number), (!title.is_empty()).then(|| title.to_string()))
}

pub fn chapter(params: &Params, url: &str, name: &str) -> Option<Chapter> {
	let (_, key) = link_keys(params, url)?;
	let (chapter_number, title) = chapter_name(name);
	Some(Chapter {
		key: key?,
		title,
		chapter_number,
		url: Some(url.into()),
		..Default::default()
	})
}

pub fn novel_page(params: &Params, slug: &str) -> Result<Document> {
	let url = novel_url(params, slug);
	html(&match params.chapters {
		// A novel url carries no query.
		Chapters::Paged => format!("{url}?pageSize={CHAPTERS_PER_PAGE}"),
		_ => url,
	})
}

fn page_chapters(params: &Params, html: &Document) -> Vec<Chapter> {
	html.select("div.m-newest2 > ul.ul-list5 > li a[href]")
		.into_iter()
		.flatten()
		.filter_map(|link| chapter(params, &link.attr("abs:href")?, &link.text()?))
		.collect()
}

pub fn chapters(params: &Params, slug: &str, page: Option<&Document>) -> Result<Vec<Chapter>> {
	let mut chapters: Vec<Chapter> = match params.chapters {
		Chapters::Paged => {
			let page = page.ok_or(error!("Missing novel page"))?;
			// The index select splits the list into ranges whose last number is the total.
			let total = page
				.select("select#indexselect option")
				.and_then(|mut options| options.next_back())
				.and_then(|option| option.text())
				.and_then(|text| {
					text.rsplit(|c: char| !c.is_ascii_digit())
						.find(|n| !n.is_empty())
						.and_then(|n| n.parse::<usize>().ok())
				})
				.unwrap_or(0);
			let mut chapters = page_chapters(params, page);
			for number in 2..=total.div_ceil(CHAPTERS_PER_PAGE) {
				let url = format!(
					"{}?pageSize={CHAPTERS_PER_PAGE}&page={number}",
					novel_url(params, slug)
				);
				chapters.extend(page_chapters(params, &html(&url)?));
			}
			chapters
		}
		Chapters::Options => {
			let id = page
				.and_then(|page| page.select_first("[data-novel-id]"))
				.and_then(|element| element.attr("data-novel-id"))
				.ok_or(error!("Missing novel id"))?;
			let url = format!("{}/ajax-chapter-option?novelId={id}", params.base_url);
			html(&url)?
				.select("option[value]")
				.into_iter()
				.flatten()
				.filter_map(|option| {
					let url = format!("{}{}", params.base_url, option.attr("value")?);
					chapter(params, &url, &option.text()?)
				})
				.collect()
		}
		Chapters::Archive => {
			let url = format!("{}/ajax/chapter-archive?novelId={slug}", params.base_url);
			html(&url)?
				.select("li[data-chapter-item] a[href]")
				.into_iter()
				.flatten()
				.filter_map(|link| {
					let name = link.attr("title").or_else(|| link.text())?;
					chapter(params, &link.attr("abs:href")?, &name)
				})
				.collect()
		}
	};
	// Every list runs oldest first.
	chapters.reverse();
	Ok(chapters)
}

fn status(text: &str) -> MangaStatus {
	match text.to_ascii_lowercase().as_str() {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		_ => MangaStatus::Unknown,
	}
}

fn content_rating(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| {
		tags.iter()
			.any(|tag| names.iter().any(|name| tag.eq_ignore_ascii_case(name)))
	};
	if has(&["Adult", "Mature"]) {
		ContentRating::NSFW
	} else if has(&["Smut", "Ecchi", "Yaoi", "Yuri"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

fn texts(elements: Option<ElementList>) -> Vec<String> {
	elements
		.into_iter()
		.flatten()
		.filter_map(|element| element.text())
		.collect()
}

pub fn details(params: &Params, html: &Document, manga: &mut Manga) -> Result<()> {
	let (title, cover, items, description) = match params.theme {
		Theme::FreeWebNovel => (
			".m-desc h1.tit",
			".m-imgtxt .pic img",
			".m-imgtxt .item",
			"h4.abstract + div.txt",
		),
		Theme::ReadNovelFull => (
			".books h3.title",
			".books .book img",
			"ul.info-meta li",
			".desc-text",
		),
	};
	manga.title = html
		.select_first(title)
		.and_then(|title| title.text())
		.ok_or(error!("Novel not found"))?;
	manga.cover = html.select_first(cover).and_then(|img| img.attr("abs:src"));
	manga.description = html
		.select_first(description)
		.map(|element| markdown::parse(&element))
		.filter(|text| !text.is_empty());
	manga.url = Some(novel_url(params, &manga.key));
	for item in html.select(items).into_iter().flatten() {
		let label = match params.theme {
			Theme::FreeWebNovel => item
				.select_first("span.glyphicon")
				.and_then(|icon| icon.attr("title")),
			Theme::ReadNovelFull => item
				.select_first("h3")
				.and_then(|heading| heading.text())
				.map(|text| text.trim_end_matches(':').into()),
		};
		let values = texts(item.select("a"));
		match label.as_deref() {
			Some("Author") => manga.authors = (!values.is_empty()).then_some(values),
			Some("Genre") => manga.tags = (!values.is_empty()).then_some(values),
			Some("Status") => {
				manga.status = values.first().map_or(MangaStatus::Unknown, |s| status(s))
			}
			_ => {}
		}
	}
	manga.content_rating = manga
		.tags
		.as_deref()
		.map_or(ContentRating::Unknown, content_rating);
	Ok(())
}
