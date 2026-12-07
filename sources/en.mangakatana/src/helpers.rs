use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, collections::BTreeSet, format},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element, Html},
		net::{Request, Response},
		std::{current_date, parse_date_with_options, sleep},
	},
	prelude::*,
};

pub const BASE_URL: &str = "https://mangakatana.com";
const SORTS: [&str; 4] = ["latest", "new", "az", "numc"];

pub fn get_html(url: &str) -> Result<Document> {
	let first = Request::get(url)?.send()?;
	match checked_html(&first) {
		Ok(doc) => Ok(doc),
		Err(_) if (200..300).contains(&first.status_code()) => {
			sleep(1);
			checked_html(&Request::get(url)?.send()?)
		}
		Err(err) => Err(err),
	}
}

// MangaKatana throttles bursts with an empty HTTP 200 body as well as non-2xx codes.
pub fn checked_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaKatana answered with HTTP {status}");
	}
	let body = response.get_string()?;
	if body.trim().is_empty() {
		bail!("MangaKatana returned an empty response");
	}
	Ok(Html::parse_with_url(body, BASE_URL)?)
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
	let slug = path.strip_prefix("/manga/")?;
	(!slug.is_empty() && !slug.contains('/') && slug != "page").then(|| path.into())
}

pub fn chapter_key(url: &str) -> Option<String> {
	let path = clean_path(url)?;
	let rest = path.strip_prefix("/manga/")?;
	let (slug, chapter) = rest.split_once('/')?;
	(!slug.is_empty() && slug != "page" && !chapter.is_empty() && !chapter.contains('/'))
		.then(|| path.into())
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
	attr(&img, "abs:src")
		.or_else(|| attr(&img, "src"))
		.or_else(|| attr(&img, "data-src"))
		.filter(|u| !u.starts_with("data:"))
		.map(|u| absolute_url(&u))
}

pub fn card(el: &Element) -> Option<Manga> {
	let link = el
		.select_first("div.text > h3 > a")
		.or_else(|| el.select_first("h3.title > a"))?;
	let href = attr(&link, "abs:href").or_else(|| attr(&link, "href"))?;
	let key = manga_key(&href)?;
	let title = link
		.own_text()
		.and_then(|t| {
			let trimmed = t.trim();
			(!trimmed.is_empty()).then(|| trimmed.into())
		})
		.or_else(|| link.text().filter(|t| !t.is_empty()))?;
	let status = el
		.select_first(".media .status")
		.and_then(|s| s.text())
		.as_deref()
		.map_or(MangaStatus::Unknown, parse_status);
	Some(Manga {
		key,
		title,
		cover: cover(el),
		status,
		..Default::default()
	})
}

pub fn browse_page(doc: &Document) -> MangaPageResult {
	let entries: Vec<Manga> = doc
		.select("#book_list > .item")
		.map(|items| items.filter_map(|item| card(&item)).collect())
		.unwrap_or_default();
	let has_next_page = !entries.is_empty() && doc.select_first("a.next.page-numbers").is_some();
	MangaPageResult {
		entries,
		has_next_page,
	}
}

// Single-match searches and the last pagination page redirect straight to `#single_book`.
pub fn single_book_card(doc: &Document, fallback_key: Option<String>) -> Option<Manga> {
	let root = doc.select_first("#single_book")?;
	let title = root
		.select_first("h1.heading")?
		.text()
		.filter(|s| !s.is_empty())?;
	let key = fallback_key.or_else(|| {
		doc.select_first("link[rel=canonical]")
			.and_then(|el| attr(&el, "href"))
			.or_else(|| {
				doc.select_first("meta[property='og:url']")
					.and_then(|el| attr(&el, "content"))
			})
			.and_then(|u| manga_key(&u))
	})?;
	let tags = genre_tags(&root);
	Some(Manga {
		key,
		title,
		cover: root.select_first("div.cover").as_ref().and_then(cover),
		status: root
			.select_first(".value.status")
			.and_then(|el| el.text())
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		content_rating: content_rating(&tags),
		..Default::default()
	})
}

// Match static `filters.json` option casing so tapped tags resolve through `matchingGenreFilter`.
pub fn normalize_tag(raw: &str) -> String {
	match raw {
		"4 koma" => "4 Koma".into(),
		"Award winning" => "Award Winning".into(),
		"One shot" => "One Shot".into(),
		"Sci-fi" => "Sci-Fi".into(),
		"Sexual violence" => "Sexual Violence".into(),
		"Super power" => "Super Power".into(),
		other => other.into(),
	}
}

pub fn genre_tags(root: &Element) -> Vec<String> {
	let mut tags: Vec<String> = root
		.select(".genres > a")
		.into_iter()
		.flatten()
		.filter_map(|a| a.text())
		.filter(|s| !s.is_empty())
		.map(|s| normalize_tag(&s))
		.collect();
	tags.sort_unstable();
	tags.dedup();
	tags
}

pub fn authors(root: &Element) -> Option<Vec<String>> {
	let mut seen = BTreeSet::new();
	let names: Vec<String> = root
		.select(".authors a.author, a.author")?
		.filter_map(|link| link.text())
		.filter(|name| !name.is_empty() && seen.insert(name.clone()))
		.collect();
	(!names.is_empty()).then_some(names)
}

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

pub fn description_text(root: &Element) -> Option<String> {
	let paragraphs: Vec<String> = root
		.select(".summary > p")?
		.filter_map(|p| p.html().or_else(|| p.text()))
		.filter_map(|raw| {
			let mut text = raw.replace(['\r', '\n'], " ");
			for tag in ["<br>", "<br/>", "<br />"] {
				text = text.replace(tag, "\n");
			}
			let lines: Vec<String> = text.split('\n').filter_map(html_text).collect();
			(!lines.is_empty()).then(|| lines.join("  \n"))
		})
		.collect();
	(!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"))
}

pub fn parse_status(status: &str) -> MangaStatus {
	match status.to_ascii_lowercase().as_str() {
		s if s.contains("ongoing") => MangaStatus::Ongoing,
		s if s.contains("completed") => MangaStatus::Completed,
		s if s.contains("cancelled") || s.contains("canceled") => MangaStatus::Cancelled,
		s if s.contains("hiatus") => MangaStatus::Hiatus,
		_ => MangaStatus::Unknown,
	}
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	if tags.iter().any(|tag| {
		matches!(
			tag.to_ascii_lowercase().as_str(),
			"adult" | "erotica" | "sexual violence" | "hentai" | "smut"
		)
	}) {
		ContentRating::NSFW
	} else if tags
		.iter()
		.any(|tag| matches!(tag.to_ascii_lowercase().as_str(), "ecchi" | "gore"))
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn viewer(tags: &[String]) -> Viewer {
	if tags.iter().any(|tag| {
		matches!(
			tag.to_ascii_lowercase().as_str(),
			"manhua" | "manhwa" | "webtoon"
		)
	}) {
		Viewer::Webtoon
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

pub fn parse_chapter_label(raw: &str) -> (Option<f32>, Option<f32>, Option<String>) {
	let mut rest = raw.trim();
	let mut volume_number = None;

	for prefix in ["volume ", "vol. ", "vol.", "vol "] {
		if let Some(after_vol) = rest
			.get(..prefix.len())
			.filter(|head| head.eq_ignore_ascii_case(prefix))
			.and_then(|_| rest.get(prefix.len()..))
			&& let Some((vol, tail)) = leading_number(after_vol)
		{
			volume_number = Some(vol);
			rest = tail
				.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-'))
				.trim_start();
			break;
		}
	}

	let stripped = ["chapter ", "ch. ", "ch.", "ch "]
		.into_iter()
		.find_map(|prefix| {
			rest.get(..prefix.len())
				.filter(|head| head.eq_ignore_ascii_case(prefix))
				.and_then(|_| rest.get(prefix.len()..))
		});

	if let Some(after_ch) = stripped
		&& let Some((number, tail)) = leading_number(after_ch)
	{
		let clean_tail = tail
			.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'))
			.trim();
		let is_dup_num = !clean_tail.is_empty()
			&& clean_tail
				.split_whitespace()
				.all(|part| part.parse::<f32>().is_ok_and(|n| (n - number).abs() < 1e-4));
		let title = (!clean_tail.is_empty() && !is_dup_num).then(|| clean_tail.into());
		return (volume_number, Some(number), title);
	}

	let title = (!rest.is_empty()).then(|| rest.into());
	(volume_number, None, title)
}

pub fn parse_date_label(label: &str) -> Option<i64> {
	let lower = label.to_ascii_lowercase();
	if lower.contains("just now") {
		return Some(current_date());
	}
	if let Some(before_ago) = lower.strip_suffix(" ago") {
		let mut parts = before_ago.split_whitespace();
		if let (Some(num_str), Some(unit)) = (parts.next(), parts.next())
			&& let Ok(amount) = num_str.parse::<i64>()
		{
			let seconds = match unit {
				"second" | "seconds" | "sec" | "secs" => 1,
				"minute" | "minutes" | "min" | "mins" => 60,
				"hour" | "hours" => 3600,
				"day" | "days" => 86400,
				"week" | "weeks" => 604800,
				"month" | "months" => 2592000,
				"year" | "years" => 31536000,
				_ => 0,
			};
			if seconds > 0 {
				return Some(current_date() - amount * seconds);
			}
		}
	}
	parse_date_with_options(label, "MMM-dd-yyyy", "en_US_POSIX", "UTC")
}

pub fn chapter_from_row(row: &Element, include_url: bool) -> Option<Chapter> {
	let link = row.select_first(".chapter a")?;
	let href = attr(&link, "abs:href").or_else(|| attr(&link, "href"))?;
	let key = chapter_key(&href)?;
	let label = link.text().unwrap_or_default();
	let (volume_number, chapter_number, title) = parse_chapter_label(&label);
	let date_uploaded = row
		.select_first(".date")
		.and_then(|el| el.text())
		.and_then(|d| parse_date_label(&d))
		.or_else(|| {
			row.select_first(".update_time")
				.and_then(|el| el.text())
				.and_then(|d| parse_date_label(&d))
		});
	Some(Chapter {
		url: include_url.then(|| absolute_url(&key)),
		key,
		title,
		chapter_number,
		volume_number,
		date_uploaded,
		..Default::default()
	})
}

pub fn search_url(query: Option<&str>, page: i32, filters: &[FilterValue]) -> String {
	let page = page.max(1);
	let mut author_tap = None;
	let mut search_by = "m_name";
	for filter in filters {
		match filter {
			FilterValue::Text { id, value } if id == "author" && !value.is_empty() => {
				author_tap = Some(value.as_str());
			}
			FilterValue::Select { id, value }
				if id == "search_by" && matches!(value.as_str(), "m_name" | "author") =>
			{
				search_by = value.as_str();
			}
			_ => {}
		}
	}

	if let Some(author) = author_tap {
		let mut qs = QueryParameters::new();
		qs.push("search", Some(author));
		qs.push_encoded("search_by", Some("author"));
		return format!("{BASE_URL}/page/{}?{qs}", page);
	}
	if let Some(q) = query {
		let mut qs = QueryParameters::new();
		qs.push("search", Some(q));
		qs.push_encoded("search_by", Some(search_by));
		return format!("{BASE_URL}/page/{}?{qs}", page);
	}

	let mut qs = QueryParameters::new();
	qs.push_encoded("filter", Some("1"));
	for filter in filters {
		match filter {
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} if id == "genre" => {
				qs.push_encoded("include", Some(&included.join("_")));
				if !excluded.is_empty() {
					qs.push_encoded("exclude", Some(&excluded.join("_")));
				}
			}
			FilterValue::Select { id, value } if id == "include_mode" && value == "or" => {
				qs.push_encoded("include_mode", Some("or"));
			}
			FilterValue::Sort { id, index, .. } if id == "order" => {
				if let Some(&order) = SORTS.get(*index as usize)
					&& order != "latest"
				{
					qs.push_encoded("order", Some(order));
				}
			}
			FilterValue::Select { id, value } if id == "status" && !value.is_empty() => {
				qs.push_encoded("status", Some(value));
			}
			FilterValue::Select { id, value }
				if id == "chapters" && !value.is_empty() && value != "1" =>
			{
				qs.push_encoded("chapters", Some(value));
			}
			_ => {}
		}
	}
	format!("{BASE_URL}/manga/page/{}?{qs}", page)
}

fn array_name(script: &str) -> Option<&str> {
	for marker in ["data-src',", "data-src\","] {
		if let Some(index) = script.find(marker) {
			let after = script[index + marker.len()..].trim_start();
			let len = after
				.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
				.unwrap_or(after.len());
			if len > 0 {
				return Some(&after[..len]);
			}
		}
	}
	None
}

pub fn script_body(el: &Element) -> Option<String> {
	el.data()
		.filter(|s| !s.is_empty())
		.or_else(|| el.html())
		.or_else(|| el.text())
}

pub fn page_urls(script: &str) -> Vec<String> {
	let Some(name) = array_name(script) else {
		return Vec::new();
	};
	let Some(start) = script.find(&format!("var {name}")) else {
		return Vec::new();
	};
	let Some(open) = script[start..].find('[').map(|i| start + i + 1) else {
		return Vec::new();
	};
	let Some(close) = script[open..].find(']').map(|i| open + i) else {
		return Vec::new();
	};
	let mut urls = Vec::new();
	let mut rest = &script[open..close];
	while let Some(q_idx) = rest.find(['\'', '"']) {
		let quote = rest.as_bytes()[q_idx] as char;
		rest = &rest[q_idx + 1..];
		let Some(end) = rest.find(quote) else {
			break;
		};
		let value = rest[..end].trim();
		if !value.is_empty() && !value.contains("about:blank") {
			urls.push(value.into());
		}
		rest = &rest[end + 1..];
	}
	urls
}
