use crate::{BASE_URL, rsc};
use aidoku::{
	Chapter, ContentRating, FilterValue, HomeComponent, HomeComponentValue, HomeLayout, Link,
	Manga, MangaPageResult, MangaStatus, MangaWithChapter, Page, PageContent, Result, Viewer,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{
		html::{Element, Html},
		net::Request,
		std::current_date,
	},
	prelude::*,
};
use serde_json::Value;

pub const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1";

pub fn series_url(slug: &str) -> String {
	format!("{BASE_URL}/series/{slug}/")
}

pub fn chapter_url(slug: &str) -> String {
	format!("{BASE_URL}/{slug}/")
}

pub fn chapter_manga(chapter_slug: &str) -> Option<(String, String)> {
	// Chapter slugs end in `-chapter-<n>` or `-ch-<n>`; the rest names the series.
	let index = chapter_slug
		.rmatch_indices("-chapter-")
		.chain(chapter_slug.rmatch_indices("-ch-"))
		.map(|(index, _)| index)
		.max()?;
	let manga = &chapter_slug[..index];
	let suffix = chapter_slug[index + 1..]
		.split_once('-')
		.map(|(_, number)| number)?;
	(!manga.is_empty() && !suffix.is_empty()).then(|| (chapter_slug.into(), manga.into()))
}

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn parses_relative_times() {
		let now = 1_700_000_000;
		assert_eq!(parse_time_ago("just now", now), Some(now));
		assert_eq!(parse_time_ago("18 hours", now), Some(now - 18 * 3600));
		assert_eq!(parse_time_ago("2 months", now), Some(now - 2 * 2_592_000));
		assert_eq!(parse_time_ago("1 year", now), Some(now - 31_536_000));
		assert_eq!(parse_time_ago("yesterday", now), None);
	}

	#[aidoku_test]
	fn parses_chapter_labels() {
		assert_eq!(parse_chapter_label("Ch. 9"), Some(9.0));
		assert_eq!(parse_chapter_label("Ch. 33.5"), Some(33.5));
		assert_eq!(parse_chapter_label("Prologue"), None);
	}

	#[aidoku_test]
	fn recovers_series_from_chapter_slug() {
		assert_eq!(
			chapter_manga("c-level-magic-student-chapter-9"),
			Some((
				"c-level-magic-student-chapter-9".into(),
				"c-level-magic-student".into()
			))
		);
		assert_eq!(
			chapter_manga("doing-secret-things-ch-62"),
			Some((
				"doing-secret-things-ch-62".into(),
				"doing-secret-things".into()
			))
		);
		assert_eq!(chapter_manga("some-series"), None);
		assert_eq!(chapter_manga("-chapter-1"), None);
	}

	#[aidoku_test]
	fn builds_genre_slugs() {
		assert_eq!(slugify("School Life"), "school-life");
		assert_eq!(slugify("Sci-fi"), "sci-fi");
		assert_eq!(slugify("  "), "");
	}
}

fn absolute(url: &str) -> String {
	if url.starts_with('/') && !url.starts_with("//") {
		format!("{BASE_URL}{url}")
	} else {
		url.into()
	}
}

fn fetch(path: &str) -> Result<Value> {
	let separator = if path.contains('?') { '&' } else { '?' };
	let url = format!("{BASE_URL}{path}{separator}_rsc=1");
	let response = Request::get(&url)?
		.header("RSC", "1")
		.header("User-Agent", USER_AGENT)
		.header("Referer", &format!("{BASE_URL}/"))
		.send()?;
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("SilentQuill returned HTTP {status}");
	}
	let text = response.get_string()?;
	let root = if text.trim_start().starts_with('<') {
		let doc = Html::parse(&text)?;
		rsc::decode_document(&doc)
	} else {
		rsc::from_flight(&text)
	};
	root.ok_or_else(|| error!("No page data found at {path}"))
}

fn field_string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
	value.as_object()?.get(key)?.as_str()
}

fn first_field_string(root: &Value, key: &str) -> Option<String> {
	rsc::find(root, |value| field_string(value, key).is_some())
		.into_iter()
		.find_map(|value| field_string(value, key).map(Into::into))
}

fn element_parts(value: &Value) -> Option<(&str, &Value)> {
	let array = value.as_array()?;
	if array.len() < 4 || array[0].as_str() != Some("$") {
		return None;
	}
	let tag = array[1].as_str()?;
	let props = array.get(3)?;
	props.is_object().then_some((tag, props))
}

fn first_element_text(root: &Value, tag: &str, class: &str) -> Option<String> {
	rsc::find(root, |value| {
		element_parts(value).is_some_and(|(found, props)| {
			found == tag
				&& field_string(props, "className")
					.is_some_and(|class_name| class_name.contains(class))
		})
	})
	.into_iter()
	.find_map(|value| {
		element_parts(value)
			.and_then(|(_, props)| props.get("children"))
			.and_then(Value::as_str)
			.map(Into::into)
	})
}

fn meta_value(root: &Value, label: &str) -> Option<String> {
	rsc::find(root, |value| {
		let Some(array) = value.as_array() else {
			return false;
		};
		array.len() >= 4
			&& array[0].as_str() == Some("$")
			&& array[1].as_str() == Some("div")
			&& array[2].as_str() == Some(label)
			&& array[3].is_object()
	})
	.into_iter()
	.find_map(|value| {
		let array = value.as_array()?;
		let children = array[3].get("children")?.as_array()?;
		children.iter().find_map(|item| {
			let (tag, props) = element_parts(item)?;
			if tag != "dd" {
				return None;
			}
			props.get("children")?.as_str().map(Into::into)
		})
	})
}

pub fn slugify(text: &str) -> String {
	let mut out = String::new();
	let mut dash = false;
	for ch in text.chars() {
		if ch.is_ascii_alphanumeric() {
			if dash && !out.is_empty() {
				out.push('-');
			}
			dash = false;
			out.push(ch.to_ascii_lowercase());
		} else if !out.is_empty() {
			dash = true;
		}
	}
	out
}

fn series_slug(href: &str) -> Option<String> {
	let rest = href.strip_prefix("/series/")?.trim_end_matches('/');
	(!rest.is_empty() && !rest.contains('/')).then(|| rest.into())
}

fn chapter_slug(href: &str) -> Option<String> {
	let rest = href.strip_prefix("/series/")?.trim_end_matches('/');
	let mut parts = rest.split('/');
	parts.next()?;
	let chapter = parts.next()?;
	(parts.next().is_none() && !chapter.is_empty()).then(|| chapter.into())
}

pub fn parse_time_ago(label: &str, now: i64) -> Option<i64> {
	let label = label.trim();
	if label == "just now" {
		return Some(now);
	}
	let mut parts = label.split_whitespace();
	let count = parts.next()?.parse::<i64>().ok()?;
	let unit = parts.next()?.trim_end_matches('s');
	let seconds = match unit {
		"second" => 1,
		"minute" => 60,
		"hour" => 3600,
		"day" => 86400,
		"week" => 604800,
		"month" => 2_592_000,
		"year" => 31_536_000,
		_ => return None,
	};
	now.checked_sub(count.checked_mul(seconds)?)
}

pub fn parse_chapter_label(label: &str) -> Option<f32> {
	label.trim().strip_prefix("Ch.")?.trim().parse().ok()
}

fn parse_status(status: &str) -> MangaStatus {
	match status.trim().to_ascii_lowercase().as_str() {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		"cancelled" | "canceled" => MangaStatus::Cancelled,
		"hiatus" | "on hold" => MangaStatus::Hiatus,
		_ => MangaStatus::Unknown,
	}
}

fn content_rating(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| {
		tags.iter()
			.any(|tag| names.iter().any(|name| tag.eq_ignore_ascii_case(name)))
	};
	if has(&["adult", "erotica", "hentai", "smut"]) {
		ContentRating::NSFW
	} else if has(&["ecchi", "mature", "suggestive"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

fn normalize_description(raw: &str) -> String {
	let text = if raw.contains('<') {
		let html = raw.replace("\r\n", "\n");
		let doc = Html::parse_fragment(&html).ok();
		let selected = doc
			.as_ref()
			.and_then(|doc| doc.select_first(".md-md-container"))
			.and_then(|el| el.text());
		selected
			.or_else(|| doc.map(Element::from).and_then(|el| el.text()))
			.unwrap_or_default()
	} else {
		raw.replace("\r\n", "\n")
	};
	text.trim().into()
}

fn card_mangas(root: &Value) -> Vec<Manga> {
	let mut seen = Vec::new();
	let mut entries = Vec::new();
	for card in rsc::find(root, |value| {
		field_string(value, "className")
			.is_some_and(|class| class.contains("group flex flex-col overflow-hidden rounded-card"))
	}) {
		let Some(href) = rsc::find(card, |value| {
			field_string(value, "href").is_some_and(|href| series_slug(href).is_some())
		})
		.into_iter()
		.find_map(|value| field_string(value, "href")) else {
			continue;
		};
		let Some(slug) = series_slug(href) else {
			continue;
		};
		if seen.contains(&slug) {
			continue;
		}
		let title = first_field_string(card, "title")
			.or_else(|| first_field_string(card, "alt"))
			.filter(|title| !title.is_empty())
			.unwrap_or_else(|| slug.clone());
		let cover = first_field_string(card, "src").map(|src| absolute(&src));
		seen.push(slug.clone());
		entries.push(Manga {
			key: slug.clone(),
			title,
			cover,
			url: Some(series_url(&slug)),
			..Default::default()
		});
	}
	entries
}

pub fn search(
	query: Option<String>,
	page: i32,
	filters: Vec<FilterValue>,
) -> Result<MangaPageResult> {
	let query = query
		.map(|query| query.trim().to_string())
		.filter(|query| !query.is_empty());
	let mut genre = None;
	let mut status = None;
	for filter in filters {
		match filter {
			FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
				"genre" => genre = Some(slugify(&value)).filter(|slug| !slug.is_empty()),
				"status" => status = Some(value),
				_ => {}
			},
			FilterValue::MultiSelect { id, included, .. } if id == "genre" => {
				genre = included
					.first()
					.map(|value| slugify(value))
					.filter(|slug| !slug.is_empty());
			}
			_ => {}
		}
	}

	let mut qs = QueryParameters::new();
	if let Some(query) = query.as_deref() {
		qs.push("q", Some(query));
	}
	if let Some(genre) = genre.as_deref() {
		qs.push("genre", Some(genre));
	}
	if let Some(status) = status.as_deref() {
		qs.push("status", Some(status));
	}
	if page > 1 {
		qs.push("page", Some(&page.to_string()));
	}
	let path = if qs.is_empty() {
		"/search/".into()
	} else {
		format!("/search/?{qs}")
	};
	let root = fetch(&path)?;
	let entries = card_mangas(&root);
	let next_page = page + 1;
	let has_next_page = rsc::find(&root, |value| {
		field_string(value, "href").is_some_and(|href| {
			href.split_once("page=")
				.and_then(|(_, rest)| rest.split(['&', '#']).next())
				.and_then(|page| page.parse::<i32>().ok())
				== Some(next_page)
		})
	})
	.into_iter()
	.next()
	.is_some();
	Ok(MangaPageResult {
		entries,
		has_next_page,
	})
}

fn parse_details(root: &Value, slug: &str) -> Result<Manga> {
	let title = first_element_text(root, "h1", "font-serif")
		.filter(|title| !title.trim().is_empty())
		.ok_or_else(|| error!("SilentQuill returned no series title"))?;
	let cover = first_field_string(root, "hdSrc").map(|src| absolute(&src));
	let description = rsc::find(root, |value| field_string(value, "html").is_some())
		.into_iter()
		.find_map(|value| field_string(value, "html"))
		.map(normalize_description)
		.filter(|description| !description.is_empty());
	let status = meta_value(root, "Status")
		.map(|status| parse_status(&status))
		.unwrap_or_default();
	let mut tags: Vec<String> = rsc::find(root, |value| {
		field_string(value, "href").is_some_and(|href| href.starts_with("/search/?genre="))
	})
	.into_iter()
	.filter_map(|value| value.as_object()?.get("children")?.as_str().map(Into::into))
	.collect();
	tags.sort_unstable();
	tags.dedup();
	let content_rating = content_rating(&tags);
	Ok(Manga {
		key: slug.into(),
		title,
		cover,
		description,
		url: Some(series_url(slug)),
		tags: (!tags.is_empty()).then_some(tags),
		status,
		content_rating,
		viewer: Viewer::Unknown,
		..Default::default()
	})
}

fn parse_chapters(root: &Value, now: i64) -> Result<Vec<Chapter>> {
	let container = rsc::find(root, |value| {
		value.as_object().is_some_and(|object| {
			object
				.get("chapters")
				.and_then(Value::as_array)
				.is_some_and(|chapters| {
					chapters.first().is_some_and(|chapter| {
						chapter.get("slug").is_some() && chapter.get("chapter_no").is_some()
					})
				})
		})
	})
	.into_iter()
	.next()
	.ok_or_else(|| error!("SilentQuill returned no chapters for this series"))?;
	let mut volumes = Vec::new();
	if let Some(items) = container.get("volumes").and_then(Value::as_array) {
		for volume in items {
			let Some(id) = volume.get("id").and_then(Value::as_i64) else {
				continue;
			};
			let Some(number) = field_string(volume, "name")
				.and_then(|name| name.trim().strip_prefix("Volume "))
				.and_then(|number| number.trim().parse::<f32>().ok())
			else {
				continue;
			};
			volumes.push((id, number));
		}
	}
	let mut chapters = Vec::new();
	for item in container
		.get("chapters")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
	{
		let Some(slug) = field_string(item, "slug") else {
			continue;
		};
		let chapter_number =
			field_string(item, "chapter_no").and_then(|number| number.trim().parse::<f32>().ok());
		let title = field_string(item, "subtitle")
			.filter(|subtitle| !subtitle.trim().is_empty())
			.map(Into::into);
		let volume_number = item
			.get("volume_id")
			.and_then(Value::as_i64)
			.and_then(|id| volumes.iter().find(|(volume_id, _)| *volume_id == id))
			.map(|(_, number)| *number);
		let date_uploaded =
			field_string(item, "time_ago").and_then(|time| parse_time_ago(time, now));
		chapters.push(Chapter {
			key: slug.into(),
			title,
			chapter_number,
			volume_number,
			date_uploaded,
			url: Some(chapter_url(slug)),
			..Default::default()
		});
	}
	// The site lists oldest first; Aidoku expects newest first.
	chapters.reverse();
	Ok(chapters)
}

pub fn update_manga(mut manga: Manga, needs_details: bool, needs_chapters: bool) -> Result<Manga> {
	let root = fetch(&format!("/series/{}/", manga.key))?;
	if needs_details {
		manga.copy_from(parse_details(&root, &manga.key)?);
	}
	if needs_chapters {
		manga.chapters = Some(parse_chapters(&root, current_date())?);
	}
	Ok(manga)
}

pub fn pages(chapter_slug: &str) -> Result<Vec<Page>> {
	let root = fetch(&format!("/{chapter_slug}/"))?;
	let reader = rsc::find(&root, |value| {
		value.as_object().is_some_and(|object| {
			object.get("pages").and_then(Value::as_array).is_some()
				&& object.get("chapterSlug").is_some()
		})
	})
	.into_iter()
	.next()
	.ok_or_else(|| error!("SilentQuill returned no pages for this chapter"))?;
	// shortcut: protected chapters (protection != 0) may need the token scramble flow; upgrade if the site enables it.
	let pages: Vec<Page> = reader
		.get("pages")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|page| field_string(page, "url"))
		.map(|url| Page {
			content: PageContent::url(absolute(url)),
			..Default::default()
		})
		.collect();
	if pages.is_empty() {
		bail!("This chapter has no pages");
	}
	Ok(pages)
}

fn featured_items(root: &Value) -> Vec<Manga> {
	let mut entries = Vec::new();
	for items in rsc::find(root, |value| {
		value
			.get("items")
			.and_then(Value::as_array)
			.is_some_and(|items| {
				items.first().is_some_and(|item| {
					item.get("slug").is_some() && item.get("cover_url").is_some()
				})
			})
	}) {
		for item in items
			.get("items")
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
		{
			let Some(slug) = field_string(item, "slug") else {
				continue;
			};
			let Some(title) = field_string(item, "title").filter(|title| !title.is_empty()) else {
				continue;
			};
			let cover = field_string(item, "cover_url").map(absolute);
			let tags: Vec<String> = item
				.get("genres")
				.and_then(Value::as_array)
				.into_iter()
				.flatten()
				.filter_map(|genre| genre.as_str().map(Into::into))
				.collect();
			let description = field_string(item, "excerpt")
				.or_else(|| field_string(item, "synopsis_excerpt"))
				.map(Into::into);
			let status = field_string(item, "status")
				.map(parse_status)
				.unwrap_or_default();
			entries.push(Manga {
				key: slug.into(),
				title: title.into(),
				cover,
				description,
				url: Some(series_url(slug)),
				tags: (!tags.is_empty()).then(|| {
					let mut tags = tags;
					tags.sort_unstable();
					tags.dedup();
					tags
				}),
				status,
				content_rating: ContentRating::Safe,
				viewer: Viewer::Unknown,
				..Default::default()
			});
		}
	}
	for entry in &mut entries {
		if let Some(tags) = entry.tags.as_deref() {
			entry.content_rating = content_rating(tags);
		}
	}
	entries
}

fn latest_entries(root: &Value, now: i64) -> Vec<MangaWithChapter> {
	let mut seen = Vec::new();
	let mut entries = Vec::new();
	for article in rsc::find(root, |value| {
		field_string(value, "className").is_some_and(|class| class.contains("h-[222px]"))
	}) {
		let Some(href) = rsc::find(article, |value| {
			field_string(value, "href").is_some_and(|href| series_slug(href).is_some())
		})
		.into_iter()
		.find_map(|value| field_string(value, "href")) else {
			continue;
		};
		let Some(slug) = series_slug(href) else {
			continue;
		};
		if seen.contains(&slug) {
			continue;
		}
		let Some(link) = rsc::find(article, |value| {
			field_string(value, "href").is_some_and(|href| {
				chapter_slug(href).is_some() && href.starts_with(&format!("/series/{slug}/"))
			})
		})
		.into_iter()
		.next() else {
			continue;
		};
		let Some(chapter_href) = field_string(link, "href") else {
			continue;
		};
		let Some(ch_slug) = chapter_slug(chapter_href) else {
			continue;
		};
		let title = first_field_string(article, "title")
			.filter(|title| !title.is_empty())
			.or_else(|| first_field_string(article, "alt"))
			.unwrap_or_else(|| slug.clone());
		let cover = first_field_string(article, "src").map(|src| absolute(&src));
		let strings = rsc::strings(link);
		let label = strings
			.iter()
			.find(|text| text.starts_with("Ch. "))
			.cloned();
		let date_uploaded = strings.iter().find_map(|text| parse_time_ago(text, now));
		let chapter_number = label.as_deref().and_then(parse_chapter_label);
		seen.push(slug.clone());
		entries.push(MangaWithChapter {
			manga: Manga {
				key: slug.clone(),
				title,
				cover,
				url: Some(series_url(&slug)),
				..Default::default()
			},
			chapter: Chapter {
				key: ch_slug.clone(),
				title: chapter_number.is_none().then_some(label).flatten(),
				chapter_number,
				date_uploaded,
				url: Some(chapter_url(&ch_slug)),
				..Default::default()
			},
		});
	}
	entries
}

fn top_entries(root: &Value) -> Vec<Link> {
	let mut entries = Vec::new();
	for link in rsc::find(root, |value| {
		field_string(value, "className") == Some("group")
			&& field_string(value, "href").is_some_and(|href| series_slug(href).is_some())
	}) {
		let Some(href) = field_string(link, "href") else {
			continue;
		};
		let Some(slug) = series_slug(href) else {
			continue;
		};
		let title = first_field_string(link, "title")
			.or_else(|| first_field_string(link, "alt"))
			.filter(|title| !title.is_empty())
			.unwrap_or_else(|| slug.clone());
		let cover = first_field_string(link, "src").map(|src| absolute(&src));
		entries.push(
			Manga {
				key: slug.clone(),
				title,
				cover,
				url: Some(series_url(&slug)),
				..Default::default()
			}
			.into(),
		);
	}
	entries
}

pub fn home() -> Result<HomeLayout> {
	let root = fetch("/")?;
	let now = current_date();
	let mut components = Vec::new();
	let featured = featured_items(&root);
	if !featured.is_empty() {
		components.push(HomeComponent {
			title: Some("Featured this week".into()),
			subtitle: None,
			value: HomeComponentValue::BigScroller {
				entries: featured,
				auto_scroll_interval: Some(5.0),
			},
		});
	}
	let latest = latest_entries(&root, now);
	if !latest.is_empty() {
		components.push(HomeComponent {
			title: Some("Latest releases".into()),
			subtitle: None,
			value: HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: latest,
				listing: None,
			},
		});
	}
	let top = top_entries(&root);
	if !top.is_empty() {
		components.push(HomeComponent {
			title: Some("Top 10 this week".into()),
			subtitle: None,
			value: HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(10),
				entries: top,
				listing: None,
			},
		});
	}
	Ok(HomeLayout { components })
}
