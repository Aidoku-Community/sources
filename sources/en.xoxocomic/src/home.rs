use crate::helpers::{chapter_key, issue_number, manga_key};
use aidoku::{
	Chapter, FilterItem, FilterValue, HomeComponent, HomeComponentValue, Link, LinkValue, Listing,
	ListingKind, Manga, MangaWithChapter,
	alloc::{String, Vec, vec},
	imports::{
		html::{Document, Element},
		net::Request,
		std::{current_date, parse_date},
	},
};

/// A comic in any home page block; `cover_attr` differs between the slider and the lists.
fn entry(element: &Element, cover_attr: &str) -> Option<Manga> {
	let link = element.select_first("h3 a")?;
	let url = link.attr("abs:href")?;
	let key = manga_key(&url);
	if key.is_empty() {
		return None;
	}
	Some(Manga {
		key,
		title: link.text().filter(|title| !title.is_empty())?,
		cover: element
			.select_first("img")
			.and_then(|img| img.attr(cover_attr)),
		url: Some(url),
		..Default::default()
	})
}

/// The update grid shows "6 hours ago", "Yesterday" or a date.
fn upload_date(text: &str) -> Option<i64> {
	if text == "Yesterday" {
		return Some(current_date() - 24 * 60 * 60);
	}
	let Some(ago) = text.strip_suffix(" ago") else {
		return parse_date(text, "MM/dd/yyyy");
	};
	let (amount, unit) = ago.split_once(' ')?;
	let seconds = match unit.trim_end_matches('s') {
		"second" => 1,
		"minute" => 60,
		"hour" => 60 * 60,
		"day" => 24 * 60 * 60,
		_ => return None,
	};
	Some(current_date() - amount.parse::<i64>().ok()? * seconds)
}

fn update(element: &Element) -> Option<MangaWithChapter> {
	let manga = entry(element, "abs:data-original")?;
	let link = element.select_first("li.chapter a")?;
	let title = link.text()?;
	Some(MangaWithChapter {
		manga,
		chapter: Chapter {
			key: chapter_key(&link.attr("abs:href")?)?,
			chapter_number: issue_number(&title),
			date_uploaded: element
				.select_first("li.chapter .time")
				.and_then(|time| time.text())
				.and_then(|time| upload_date(&time)),
			title: Some(title),
			..Default::default()
		},
	})
}

fn component(title: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}

/// Splits a trailing "(2024)", "(2024-)" or "(2000-2011)" off a title.
fn split_years(title: &str) -> (&str, Option<&str>) {
	let year = |value: &str| value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit());
	title
		.strip_suffix(')')
		.and_then(|rest| rest.rsplit_once(" ("))
		.filter(|(name, years)| {
			let (from, to) = years.split_once('-').unwrap_or((years, ""));
			!name.is_empty() && year(from) && (to.is_empty() || year(to))
		})
		.map_or((title, None), |(name, years)| (name, Some(years)))
}

/// A banner entry. The banner's line under the title is the authors field, so the
/// year goes there; opening the comic restores the full title and real authors.
fn banner_entry(mut manga: Manga) -> Manga {
	let (name, years) = split_years(&manga.title);
	if let Some(years) = years {
		manga.authors = Some(vec![years.into()]);
		manga.title = name.into();
	}
	manga
}

/// A card with the year under its title; anything longer is cut off.
fn card(manga: Manga) -> Link {
	let (name, years) = split_years(&manga.title);
	Link {
		title: name.into(),
		subtitle: years.map(String::from),
		image_url: manga.cover.clone(),
		value: Some(LinkValue::Manga(manga)),
	}
}

/// The release year in a series page's info list.
fn released(html: &Document) -> Option<String> {
	html.select("ul.list-info li")?
		.filter_map(|item| item.text())
		.filter(|text| text.contains("Released"))
		.find_map(|text| {
			text.split(|c: char| !c.is_ascii_digit())
				.find(|part| part.len() == 4)
				.map(String::from)
		})
}

fn series_cover(html: &Document) -> Option<String> {
	html.select_first("div.col-image img")?.attr("abs:src")
}

fn add_details(manga: &mut Manga, html: &Document) {
	if let Some(cover) = series_cover(html) {
		manga.cover = Some(cover);
	}
	manga.description = html
		.select_first("div.detail-content p")
		.and_then(|p| p.text())
		.filter(|text| !text.is_empty());
	manga.tags = html
		.select("li.kind p.col-xs-8 a")
		.map(|links| {
			links
				.filter_map(|link| link.text())
				.collect::<Vec<String>>()
		})
		.filter(|tags| !tags.is_empty());
	// A year already taken from the title is kept.
	if manga.authors.is_none() {
		manga.authors = released(html).map(|year| vec![year]);
	}
}

/// Empties the banner, returning its entries.
pub fn take_banner(components: &mut [HomeComponent]) -> Vec<Manga> {
	components
		.iter_mut()
		.find_map(|component| match &mut component.value {
			HomeComponentValue::BigScroller { entries, .. } => Some(core::mem::take(entries)),
			_ => None,
		})
		.unwrap_or_default()
}

pub fn restore_banner(components: &mut [HomeComponent], banner: Vec<Manga>) {
	for component in components {
		if let HomeComponentValue::BigScroller { entries, .. } = &mut component.value {
			*entries = banner;
			return;
		}
	}
}

fn rails(components: &mut [HomeComponent]) -> impl Iterator<Item = &mut Vec<Link>> {
	components
		.iter_mut()
		.filter_map(|component| match &mut component.value {
			HomeComponentValue::Scroller { entries, .. } => Some(entries),
			_ => None,
		})
}

/// Empties the ranking rows, returning their entries in page order.
pub fn take_rails(components: &mut [HomeComponent]) -> Vec<Vec<Link>> {
	rails(components).map(core::mem::take).collect()
}

pub fn restore_rails(components: &mut [HomeComponent], held: Vec<Vec<Link>>) {
	for (rail, entries) in rails(components).zip(held) {
		*rail = entries;
	}
}

/// Requests each item's series page at once and applies the ones that arrive.
fn with_series_pages<T>(
	items: impl Iterator<Item = T>,
	url: fn(&T) -> Option<&str>,
	apply: fn(T, &Document),
) {
	let (items, requests): (Vec<T>, Vec<Request>) = items
		.filter_map(|item| {
			let request = Request::get(url(&item)?).ok()?.timeout(10.0);
			Some((item, request))
		})
		.unzip();
	for (item, response) in items.into_iter().zip(Request::send_all(requests)) {
		if let Some(html) = response.ok().and_then(|response| response.get_html().ok()) {
			apply(item, &html);
		}
	}
}

/// The slider has no synopsis or genres, so the banner is filled from series pages.
pub fn fill_banner(banner: &mut [Manga]) {
	with_series_pages(banner.iter_mut(), |manga| manga.url.as_deref(), add_details);
}

/// The rankings only have tiny or placeholder images and often no year.
pub fn fill_rails(rails: &mut [Vec<Link>]) {
	with_series_pages(
		rails.iter_mut().flatten(),
		|link| match &link.value {
			Some(LinkValue::Manga(manga)) => manga.url.as_deref(),
			_ => None,
		},
		|link, html| {
			if let Some(cover) = series_cover(html) {
				link.image_url = Some(cover);
			}
			if link.subtitle.is_none() {
				link.subtitle = released(html);
			}
			if let Some(LinkValue::Manga(manga)) = &mut link.value {
				manga.cover = link.image_url.as_deref().map(String::from);
			}
		},
	);
}

fn banner(html: &Document) -> Option<HomeComponent> {
	let entries: Vec<Manga> = html
		.select(".items-slide .item")?
		.filter_map(|item| entry(&item, "abs:data-src"))
		.map(banner_entry)
		.collect();
	(!entries.is_empty()).then(|| {
		component(
			"Trending Comics",
			HomeComponentValue::BigScroller {
				entries,
				auto_scroll_interval: Some(8.0),
			},
		)
	})
}

fn ranking(html: &Document, title: &str, selector: &str) -> Option<HomeComponent> {
	let entries: Vec<Link> = html
		.select(selector)?
		.filter_map(|item| entry(&item, "abs:data-original").map(card))
		.collect();
	(!entries.is_empty()).then(|| {
		component(
			title,
			HomeComponentValue::Scroller {
				entries,
				listing: None,
			},
		)
	})
}

fn daily_updates(html: &Document) -> Option<HomeComponent> {
	let entries: Vec<MangaWithChapter> = html
		.select("div.items div.item")?
		.filter_map(|item| update(&item))
		.collect();
	(!entries.is_empty()).then(|| {
		component(
			"Daily Updates",
			HomeComponentValue::MangaChapterList {
				page_size: Some(6),
				entries,
				listing: Some(Listing {
					id: "comic-update".into(),
					name: "Daily Updates".into(),
					kind: ListingKind::Default,
				}),
			},
		)
	})
}

/// The home page blocks: Trending as the banner, with the rankings as rows.
pub fn components(html: &Document) -> Vec<HomeComponent> {
	let mut components: Vec<HomeComponent> = [
		banner(html),
		ranking(html, "Top Week", "#topWeek .t-item"),
		daily_updates(html),
		ranking(html, "Top Month", "#topMonth .t-item"),
	]
	.into_iter()
	.flatten()
	.collect();

	// The page repeats the menu, so only the first copy is read.
	let genres: Vec<FilterItem> = html
		.select_first("ul.megamenu")
		.and_then(|menu| menu.select("ul.nav li a"))
		.map(|links| {
			links
				.filter_map(|link| {
					let url = link.attr("abs:href")?;
					let slug = String::from(url.rsplit('/').next()?);
					Some(FilterItem {
						title: link.text().filter(|title| !title.is_empty())?,
						values: Some(vec![FilterValue::Select {
							id: "genre".into(),
							value: slug,
						}]),
					})
				})
				.collect()
		})
		.unwrap_or_default();
	if !genres.is_empty() {
		components.push(component("Genres", HomeComponentValue::Filters(genres)));
	}

	components
}
