use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, collections::BTreeSet, format, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element, Html},
		net::{Request, Response},
	},
	prelude::*,
};

pub const BASE_URL: &str = "https://mangapill.com";

pub fn get_html(url: &str) -> Result<Document> {
	checked_html(&Request::get(url)?.send()?)
}

// Non-2xx pages render an HTML shell that would otherwise parse as an empty list.
pub fn checked_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaPill answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn absolute_url(path: &str) -> String {
	if path.starts_with("https://") || path.starts_with("http://") {
		path.into()
	} else if path.starts_with("//") {
		format!("https:{path}")
	} else if path.starts_with('/') {
		format!("{BASE_URL}{path}")
	} else {
		format!("{BASE_URL}/{path}")
	}
}

fn clean_path(url: &str) -> Option<&str> {
	let raw = if url.starts_with('/') {
		url
	} else {
		url.strip_prefix(BASE_URL)?
	};
	let path = raw
		.split(['?', '#'])
		.next()
		.unwrap_or(raw)
		.trim_end_matches('/');
	(!path.is_empty()).then_some(path)
}

pub fn manga_key(url: &str) -> Option<String> {
	let path = clean_path(url)?;
	let rest = path.strip_prefix("/manga/")?;
	let (id, slug) = rest.split_once('/')?;
	(!id.is_empty() && !slug.is_empty() && !slug.contains('/')).then(|| path.into())
}

pub fn chapter_key(url: &str) -> Option<String> {
	let path = clean_path(url)?;
	let rest = path.strip_prefix("/chapters/")?;
	let (id, slug) = rest.split_once('/')?;
	(!id.is_empty() && !slug.is_empty() && !slug.contains('/')).then(|| path.into())
}

pub fn chapter_manga_key(key: &str) -> Option<String> {
	let path = chapter_key(key)?;
	let (ids, chapter_slug) = path.strip_prefix("/chapters/")?.split_once('/')?;
	let id = ids.split('-').next().filter(|s| !s.is_empty())?;
	let (slug, _) = chapter_slug.rsplit_once("-chapter-")?;
	(!slug.is_empty()).then(|| format!("/manga/{id}/{slug}"))
}

pub fn pasted_manga_key(query: &str) -> Option<String> {
	query.trim().strip_prefix(BASE_URL).and_then(manga_key)
}

pub fn attr(el: &Element, name: &str) -> Option<String> {
	el.attr(name).and_then(|v| {
		let trimmed = v.trim();
		(!trimmed.is_empty()).then(|| trimmed.into())
	})
}

pub fn cover(el: &Element) -> Option<String> {
	let img = el.select_first("img")?;
	attr(&img, "data-src")
		.or_else(|| attr(&img, "src"))
		.filter(|u| !u.starts_with("data:"))
		.map(|u| absolute_url(&u))
}

pub fn card(el: &Element) -> Option<Manga> {
	let link = el.select_first("a[href^='/manga/']")?;
	let key = manga_key(&attr(&link, "href")?)?;
	let title = link
		.select_first("div.line-clamp-2")
		.or_else(|| el.select_first("div.line-clamp-2"))?
		.text()
		.filter(|s| !s.is_empty())?;
	Some(Manga {
		key,
		title,
		cover: cover(el),
		..Default::default()
	})
}

pub fn unique_cards<I>(elements: I) -> Vec<Manga>
where
	I: IntoIterator<Item = Element>,
{
	let mut seen = BTreeSet::new();
	elements
		.into_iter()
		.filter_map(|element| card(&element))
		.filter(|manga| seen.insert(manga.key.clone()))
		.collect()
}

pub fn browse_page(doc: &Document, paged: bool) -> MangaPageResult {
	let entries = doc
		.select(".grid > div:not([class])")
		.map(unique_cards)
		.unwrap_or_default();
	let has_next_page = paged
		&& !entries.is_empty()
		&& doc.select("a.btn.btn-sm").is_some_and(|mut links| {
			links.any(|a| a.text().is_some_and(|t| t.eq_ignore_ascii_case("next")))
		});
	MangaPageResult {
		entries,
		has_next_page,
	}
}

pub fn series_card(doc: &Document, key: String) -> Option<Manga> {
	let title = doc
		.select_first("div.container h1")?
		.text()
		.filter(|s| !s.is_empty())?;
	let tags = genre_tags(doc);
	Some(Manga {
		key,
		title,
		cover: doc
			.select_first("div.container img.lazy, div.container img[data-src]")
			.and_then(|img| {
				attr(&img, "data-src")
					.or_else(|| attr(&img, "src"))
					.filter(|u| !u.starts_with("data:"))
					.map(|u| absolute_url(&u))
			}),
		status: info(doc, "Status")
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		content_rating: content_rating(&tags),
		..Default::default()
	})
}

pub fn info(doc: &Document, label: &str) -> Option<String> {
	doc.select("div.grid > div")?
		.find(|cell| {
			cell.select_first("label")
				.and_then(|l| l.text())
				.is_some_and(|t| t.eq_ignore_ascii_case(label))
		})
		.and_then(|cell| cell.select_first("label + div")?.text())
		.filter(|s| !s.is_empty())
}

pub fn genre_tags(doc: &Document) -> Vec<String> {
	let mut tags: Vec<String> = doc
		.select("a[href*='genre=']")
		.into_iter()
		.flatten()
		.filter_map(|a| a.text())
		.filter(|s| !s.is_empty())
		.collect();
	tags.sort_unstable();
	tags.dedup();
	tags
}

// Wrapping in `#text` lets the test runner parse HTML fragments that lack a `<body>`.
fn html_text(value: &str) -> Option<String> {
	if value.contains(['&', '<']) {
		Html::parse(format!("<div id=text>{value}</div>"))
			.ok()?
			.select_first("#text")?
			.text()
	} else {
		let trimmed = value.trim();
		(!trimmed.is_empty()).then(|| trimmed.into())
	}
	.filter(|s| !s.is_empty())
}

pub fn description_text(raw_html: &str) -> Option<String> {
	let mut text = raw_html.replace(['\r', '\n'], " ");
	for (tag, replacement) in [
		("<br>", "\n"),
		("<br/>", "\n"),
		("<br />", "\n"),
		("</p>", "\n\n"),
	] {
		text = text.replace(tag, replacement);
	}
	for (tags, marker) in [
		(["<b>", "</b>", "<strong>", "</strong>"], "**"),
		(["<i>", "</i>", "<em>", "</em>"], "*"),
	] {
		for tag in tags {
			text = text.replace(tag, marker);
		}
	}
	let mut paragraphs: Vec<String> = Vec::new();
	let mut lines: Vec<String> = Vec::new();
	for line in text.split('\n').chain([""]) {
		if let Some(clean) = html_text(line) {
			lines.push(clean);
		} else if !lines.is_empty() {
			paragraphs.push(lines.join("  \n"));
			lines.clear();
		}
	}
	(!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"))
}

pub fn parse_status(status: &str) -> MangaStatus {
	match status.to_ascii_lowercase().as_str() {
		s if s.contains("publishing") || s.contains("not yet published") => MangaStatus::Ongoing,
		s if s.contains("finished") => MangaStatus::Completed,
		s if s.contains("on hiatus") => MangaStatus::Hiatus,
		s if s.contains("discontinued") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	if tags.iter().any(|tag| {
		matches!(
			tag.to_ascii_lowercase().as_str(),
			"hentai" | "erotica" | "smut" | "adult"
		)
	}) {
		ContentRating::NSFW
	} else if tags.iter().any(|tag| tag.eq_ignore_ascii_case("ecchi")) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn viewer(series_type: Option<&str>, tags: &[String]) -> Viewer {
	if series_type.is_some_and(|kind| {
		matches!(
			kind.to_ascii_lowercase().as_str(),
			"manhua" | "manhwa" | "webtoon"
		)
	}) || tags.iter().any(|tag| {
		matches!(
			tag.to_ascii_lowercase().as_str(),
			"manhua" | "manhwa" | "webtoon"
		)
	}) {
		Viewer::Webtoon
	} else if series_type.is_some_and(|kind| kind.eq_ignore_ascii_case("oel")) {
		Viewer::LeftToRight
	} else {
		Viewer::RightToLeft
	}
}

fn leading_number(text: &str) -> Option<(f32, &str)> {
	let text = text.trim_start();
	let mut len = 0;
	let mut decimal = false;
	for ch in text.chars() {
		if ch.is_ascii_digit() {
			len += ch.len_utf8();
		} else if ch == '.' && !decimal && len > 0 {
			decimal = true;
			len += 1;
		} else {
			break;
		}
	}
	if len == 0 {
		return None;
	}
	let num_str = text[..len].trim_end_matches('.');
	let number = num_str.parse::<f32>().ok()?;
	Some((number, text.strip_prefix(num_str).unwrap_or_default()))
}

// Alternate uploads on MangaPill prefix labels with `Group N Chapter M`.
pub fn parse_chapter_label(raw: &str) -> (Option<f32>, Option<String>, Option<Vec<String>>) {
	let mut rest = raw.trim();
	let mut scanlators = None;
	if let Some(after_group) = rest
		.get(..6)
		.filter(|head| head.eq_ignore_ascii_case("group "))
		.and_then(|_| rest.get(6..))
		&& let Some((group_num, tail)) = leading_number(after_group)
	{
		let tail_trimmed = tail.trim_start();
		if tail_trimmed
			.get(..7)
			.is_some_and(|h| h.eq_ignore_ascii_case("chapter"))
		{
			let formatted = format!("{group_num}");
			let group_str = formatted.strip_suffix(".0").unwrap_or(&formatted);
			scanlators = Some(vec![format!("Group {group_str}")]);
			rest = tail_trimmed;
		}
	}

	let stripped = ["chapter ", "ch. ", "ch.", "ch ", "#"]
		.into_iter()
		.find_map(|prefix| {
			rest.get(..prefix.len())
				.filter(|head| head.eq_ignore_ascii_case(prefix))
				.and_then(|_| rest.get(prefix.len()..))
		});

	if let Some(after_prefix) = stripped
		&& let Some((number, tail)) = leading_number(after_prefix)
	{
		let clean_tail = tail
			.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'))
			.trim();
		let is_dup_num = !clean_tail.is_empty()
			&& clean_tail
				.split_whitespace()
				.all(|part| part.parse::<f32>().is_ok_and(|n| (n - number).abs() < 1e-4));
		let title = (!clean_tail.is_empty() && !is_dup_num).then(|| clean_tail.into());
		return (Some(number), title, scanlators);
	}

	let title = (!rest.is_empty()).then(|| rest.into());
	(None, title, scanlators)
}

pub fn chapter_from_link(link: &Element) -> Option<Chapter> {
	let href = attr(link, "href")?;
	let key = chapter_key(&href)?;
	let label = link.text().unwrap_or_default();
	let (chapter_number, title, scanlators) = parse_chapter_label(&label);
	Some(Chapter {
		url: Some(absolute_url(&key)),
		key,
		title,
		chapter_number,
		scanlators,
		..Default::default()
	})
}

pub fn search_url(query: Option<&str>, page: i32, filters: &[FilterValue]) -> String {
	let mut qs = QueryParameters::new();
	qs.push_encoded("page", Some(&page.max(1).to_string()));
	if query.is_some() {
		qs.push("q", query);
	}
	for filter in filters {
		match filter {
			FilterValue::Select { id, value } if id == "type" && !value.is_empty() => {
				qs.push_encoded("type", Some(value));
			}
			FilterValue::Select { id, value } if !value.is_empty() => {
				qs.push(id, Some(value));
			}
			FilterValue::MultiSelect { id, included, .. } if id == "genre" => {
				for value in included {
					qs.push(id, Some(value));
				}
			}
			_ => {}
		}
	}
	format!("{BASE_URL}/search?{qs}")
}
