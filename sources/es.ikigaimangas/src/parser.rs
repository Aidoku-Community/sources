use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, Viewer,
	alloc::{String, Vec, vec},
	imports::{
		html::{Document, Element},
		std::parse_date,
	},
};

use crate::helpers::{chapter_key, chapter_url, manga_key, manga_url};

/// The last link of the pagination is the "next" arrow, disabled on the last page.
pub fn has_next_page(html: &Document) -> bool {
	html.select_first("nav[aria-label=pagination] > a:last-child")
		.is_some_and(|next| !next.has_class("btn-disabled"))
}

/// The number of the last page, from links labeled "Página N".
pub fn last_page(html: &Document) -> i32 {
	html.select("nav[aria-label=pagination] > a[aria-label^='Página ']")
		.map(|links| {
			links
				.filter_map(|link| {
					link.attr("aria-label")?
						.strip_prefix("Página ")?
						.parse()
						.ok()
				})
				.max()
				.unwrap_or(1)
		})
		.unwrap_or(1)
}

pub fn parse_manga_page(html: &Document, base_url: &str, selector: &str) -> MangaPageResult {
	MangaPageResult {
		entries: parse_cards(html, base_url, selector),
		has_next_page: has_next_page(html),
	}
}

/// Series cards. `selector` matches the card link, or an element with the link inside.
pub fn parse_cards(html: &Document, base_url: &str, selector: &str) -> Vec<Manga> {
	html.select(selector)
		.map(|cards| {
			cards
				.filter_map(|card| parse_card(&card, base_url))
				.collect()
		})
		.unwrap_or_default()
}

fn parse_card(card: &Element, base_url: &str) -> Option<Manga> {
	// The site also has novels, which can't be read here.
	if card
		.select(".badge")
		.is_some_and(|mut badges| badges.any(|badge| badge.text().as_deref() == Some("Novela")))
	{
		return None;
	}
	let href = card
		.attr("abs:href")
		.filter(|href| !href.is_empty())
		.or_else(|| card.select_first("a[href*='/series/']")?.attr("abs:href"))?;
	let key = manga_key(&href)?;
	let img = card.select_first("img");
	let title = card
		.select_first(".card-title, h3")
		.and_then(|title| title.text())
		.or_else(|| img.as_ref()?.attr("alt"))?;
	Some(Manga {
		title,
		cover: img.and_then(|img| img.attr("abs:src")),
		url: Some(manga_url(base_url, &key)),
		key,
		..Default::default()
	})
}

/// The featured series at the top of the home page.
pub fn parse_hero(html: &Document, base_url: &str) -> Vec<Manga> {
	html.select("section[aria-label='Series destacadas'] li.splide__slide")
		.map(|slides| {
			slides
				.filter_map(|slide| {
					let key = manga_key(&slide.select_first("a[href]")?.attr("abs:href")?)?;
					// The slide has no cover, only the series' key art.
					let art = slide.select_first("figure img[alt]")?;
					Some(Manga {
						title: art.attr("alt")?,
						cover: art.attr("abs:src"),
						description: slide
							.select_first(".hero-text-anim > span.text-xs")
							.and_then(|text| text.text()),
						url: Some(manga_url(base_url, &key)),
						key,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

/// Fills in a series from its page.
pub fn parse_manga_details(html: &Document, base_url: &str, manga: &mut Manga) {
	let Some(card) = html.select_first("main article.card") else {
		return;
	};
	if let Some(title) = card.select_first("h1").and_then(|h1| h1.text()) {
		manga.title = title;
	}
	if let Some(cover) = card
		.select_first("figure > img")
		.and_then(|img| img.attr("abs:src"))
	{
		manga.cover = Some(cover);
	}
	manga.description = card
		.select_first(".card-body > p")
		.and_then(|description| description.text());

	// The badges over the cover are the type and the status.
	let kind = card
		.select_first("figure a[href*='tipos']")
		.and_then(|badge| badge.text());
	manga.status = match card
		.select_first("figure a[href*='estados']")
		.and_then(|badge| badge.text())
		.as_deref()
	{
		Some("En Curso") => MangaStatus::Ongoing,
		Some("Completa") => MangaStatus::Completed,
		Some("Hiatus") => MangaStatus::Hiatus,
		Some("Cancelada" | "Abandonada") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	};

	let tags: Vec<String> = card
		.select(".card-body a[href*='generos']")
		.map(|links| links.filter_map(|link| link.text()).collect())
		.unwrap_or_default();
	manga.content_rating = if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "+18" | "Adulto" | "Smut"))
	{
		ContentRating::NSFW
	} else if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "Ecchi" | "Maduro"))
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	};
	// Cómics are almost all manhwa; mangas are their own type.
	manga.viewer = match kind.as_deref() {
		Some("Manga") => Viewer::RightToLeft,
		Some("Cómic") => Viewer::Webtoon,
		_ => Viewer::Unknown,
	};
	manga.tags = Some(tags).filter(|tags| !tags.is_empty());
	manga.url = Some(manga_url(base_url, &manga.key));
}

/// The group that translates the series, credited on every chapter.
pub fn parse_team(html: &Document) -> Option<String> {
	html.select_first("main article.card a[href*='/grupos/'] b")?
		.text()
}

/// A page of the chapter list of a series page, newest first.
pub fn parse_chapters(html: &Document, base_url: &str, team: Option<&str>) -> Vec<Chapter> {
	html.select("section.card > ul.grid a.card[href*='/capitulo/']")
		.map(|links| {
			links
				.filter_map(|link| {
					let key = chapter_key(&link.attr("abs:href")?)?;
					let (chapter_number, title) =
						parse_chapter_label(&link.select_first(".card-title")?.text()?);
					Some(Chapter {
						title,
						chapter_number,
						date_uploaded: link
							.select_first("time[datetime]")
							.and_then(|time| parse_site_date(&time.attr("datetime")?)),
						scanlators: team.map(|team| vec![team.into()]),
						url: Some(chapter_url(base_url, &key)),
						key,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

/// Dates look like `Fri Dec 04 2026 21:37:00 GMT+0000 (Coordinated Universal Time)`.
fn parse_site_date(date: &str) -> Option<i64> {
	let date = date.split(" (").next()?;
	parse_date(date, "EEE MMM dd yyyy HH:mm:ss 'GMT'Z")
}

/// Splits `Capítulo 90.5: Hiatus` into the number and the rest of the title.
fn parse_chapter_label(label: &str) -> (Option<f32>, Option<String>) {
	let Some(rest) = label.strip_prefix("Capítulo") else {
		return (None, Some(label.into()));
	};
	let (number, title) = rest.split_once(':').unwrap_or((rest, ""));
	let title = title.trim();
	(
		number.trim().parse().ok(),
		(!title.is_empty()).then(|| title.into()),
	)
}

/// The reader only has `img` tags for the pages, labeled "Página N".
pub fn parse_page_urls(html: &Document) -> Vec<String> {
	html.select("section img[alt^='Página']")
		.map(|images| images.filter_map(|img| img.attr("abs:src")).collect())
		.unwrap_or_default()
}

/// The reader links back to its series.
pub fn parse_reader_manga_key(html: &Document) -> Option<String> {
	html.select("a.group[href*='/series/']")?
		.find_map(|link| manga_key(&link.attr("abs:href")?))
}
