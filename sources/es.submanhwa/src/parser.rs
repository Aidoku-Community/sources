use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, Viewer,
	alloc::{String, Vec},
	imports::{
		html::{Document, Element},
		std::parse_date_with_options,
	},
	prelude::*,
};

use crate::helpers::{chapter_key, chapter_url, manga_key, manga_url};

const NSFW_TAGS: &[&str] = &[
	"ecchi",
	"+18",
	"smut",
	"fetiches",
	"yaoi",
	"milf",
	"milfs",
	"mujer madura",
	"gore",
	"erótico",
	"dominación",
	"mujer casada",
	"ntr",
	"netori",
	"infidelidad",
	"maduras",
	"orgias",
	"bdsm",
];

pub fn has_next_page(html: &Document) -> bool {
	html.select_first(".lib-pages a[aria-label=Siguiente]")
		.is_some()
}

pub fn parse_library(html: &Document) -> MangaPageResult {
	MangaPageResult {
		entries: parse_manga_cards(html, "a.lib-card"),
		has_next_page: has_next_page(html),
	}
}

pub fn parse_manga_cards(html: &Document, selector: &str) -> Vec<Manga> {
	html.select(selector)
		.map(|cards| cards.filter_map(|card| parse_manga_card(&card)).collect())
		.unwrap_or_default()
}

fn parse_manga_card(card: &Element) -> Option<Manga> {
	let key = manga_key(&card.attr("abs:href")?)?;
	Some(Manga {
		title: card.select_first(".lib-title")?.text()?,
		cover: card.select_first("img").and_then(|img| img.attr("abs:src")),
		url: Some(manga_url(&key)),
		key,
		..Default::default()
	})
}

pub fn parse_manga_details(html: &Document, manga: &mut Manga) {
	let info = html.select_first(".sr-info");
	let meta = info.as_ref().and_then(|el| el.select_first(".sr-meta"));

	if let Some(title) = info
		.as_ref()
		.and_then(|el| el.select_first("h1"))
		.and_then(|h1| h1.text())
	{
		manga.title = title;
	}

	if let Some(cover) = html
		.select_first("img.sr-cover")
		.and_then(|img| img.attr("abs:src"))
	{
		manga.cover = Some(cover);
	}

	manga.description = html
		.select_first(".sr-summary > p")
		.and_then(|p| p.text())
		.filter(|s| !s.is_empty());

	manga.status = if info
		.as_ref()
		.and_then(|el| el.select_first(".ongoing"))
		.is_some()
	{
		MangaStatus::Ongoing
	} else if info
		.as_ref()
		.and_then(|el| el.select_first(".ended"))
		.is_some()
	{
		MangaStatus::Completed
	} else {
		MangaStatus::Unknown
	};

	let authors: Vec<String> = meta
		.as_ref()
		.and_then(|m| m.select("dt:contains(Autor(es)) + dd a"))
		.map(|els| els.filter_map(|a| a.text()).collect())
		.unwrap_or_default();
	manga.authors = (!authors.is_empty()).then_some(authors);

	let artists: Vec<String> = meta
		.as_ref()
		.and_then(|m| m.select("dt:contains(Artist(s)) + dd a"))
		.map(|els| els.filter_map(|a| a.text()).collect())
		.unwrap_or_default();
	manga.artists = (!artists.is_empty()).then_some(artists);

	let tags: Vec<String> = info
		.as_ref()
		.and_then(|el| el.select(".sr-badge.type, .sr-cat, .sr-tag"))
		.map(|els| els.filter_map(|t| t.own_text()).collect())
		.unwrap_or_default();

	manga.viewer = Viewer::Webtoon; // Most series are in webtoon mode
	manga.content_rating = if info
		.as_ref()
		.and_then(|el| el.select_first("span.sr-18, span.type:contains(cómics 3d)"))
		.is_some()
		|| tags.iter().any(|tag| {
			NSFW_TAGS
				.iter()
				.any(|nsfw_tag| tag.trim().eq_ignore_ascii_case(nsfw_tag))
		}) {
		ContentRating::NSFW
	} else {
		ContentRating::Safe
	};

	manga.tags = (!tags.is_empty()).then_some(tags);
	manga.url = Some(manga_url(&manga.key));
}

pub fn parse_manga_id(html: &Document) -> Option<String> {
	html.select_first("#item-rating")?.attr("data-item")
}

pub fn parse_chapters(html: &Document, manga_key: &str) -> Vec<Chapter> {
	html.select("[id^=chapter-card]")
		.map(|cards| {
			cards
				.filter_map(|el| {
					let a = el.select_first("a.lc-t")?;
					let key = chapter_key(&a.attr("abs:href")?)?;
					let title = a.text()?;
					let date_uploaded = el
						.select_first(".lc-d")
						.and_then(|d| d.own_text())
						.and_then(|d| {
							let clean = d.strip_prefix("🕒 ").unwrap_or(&d).trim();
							parse_date_with_options(clean, "d MMM. yyyy", "en_US_POSIX", "current")
						});
					Some(Chapter {
						title: Some(title),
						chapter_number: key.parse().ok(),
						url: Some(chapter_url(manga_key, &key)),
						date_uploaded,
						key,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn parse_page_urls(html: &Document) -> Vec<String> {
	html.select("#all img")
		.map(|images| {
			images
				.filter_map(|img| {
					["abs:data-src", "abs:data-lazy-src", "abs:src"]
						.into_iter()
						.find_map(|attr| img.attr(attr).filter(|url| !url.trim().is_empty()))
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn parse_hero(html: &Document) -> Vec<Manga> {
	html.select("#hero .hero-slide")
		.map(|slides| {
			slides
				.filter_map(|slide| {
					let link = slide.select_first("h2.hero-title > a")?;
					let key = manga_key(&link.attr("abs:href")?)?;
					let title = link.text()?;
					let cover = slide
						.select_first("a.hero-cover img")
						.and_then(|img| img.attr("abs:src"));
					let description = slide
						.select_first("p.hero-summary")
						.and_then(|p| p.text())
						.filter(|s| !s.is_empty());
					Some(Manga {
						title,
						cover,
						description,
						url: Some(manga_url(&key)),
						key,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn parse_update_mangas(html: &Document, panel_id: &str) -> Vec<Manga> {
	html.select(format!("#{panel_id} a.up-card"))
		.map(|cards| {
			cards
				.filter_map(|card| {
					if card.select_first(".type-badge:contains(video)").is_some() {
						return None;
					}
					let title = card.select_first(".up-title")?.text()?;
					let key = manga_key(&card.attr("abs:href")?)?;
					let cover = card
						.select_first(".up-cover img")
						.and_then(|img| img.attr("abs:src"));
					Some(Manga {
						title,
						cover,
						url: Some(manga_url(&key)),
						key,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}
