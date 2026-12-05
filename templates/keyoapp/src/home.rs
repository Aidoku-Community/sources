use crate::{
	Params,
	helpers::{
		chapter_date, chapter_from_link, chapter_parts, content_rating, livewire_path,
		manga_from_card, manga_from_cover_link, manga_from_link, names, tags,
	},
	settings,
};
use aidoku::{
	Chapter, HomeComponent, HomeComponentValue, HomeLayout, Link, Manga, MangaWithChapter,
	alloc::{String, Vec, string::ToString},
	helpers::string::StripPrefixOrSelf,
	imports::{
		html::{Document, Element},
		std::parse_date_with_options,
	},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Clone, Copy)]
pub enum Feed {
	Featured,
	// The row under the heading with the section's title, in any case
	Heading,
	// The row under a heading the home shows under another title
	Under(&'static str),
	// A V2 page by its path
	Page(&'static str),
	// A Latest chapters tab by its `switchType` name
	Tab(&'static str),
}

#[derive(Clone, Copy)]
pub enum Layout {
	Row,
	Big,
	Ranked(i32),
	Chapters,
}

pub type Section = (&'static str, Feed, Layout);

pub fn parse_home(params: &Params, html: &Document) -> HomeLayout {
	let mut components = Vec::new();

	let featured: Vec<Manga> = html
		.select("a.splide__slide[href*='/series/']")
		.into_iter()
		.flatten()
		.filter(|slide| !slide.has_class("splide__slide--clone"))
		.filter_map(|slide| manga_from_link(&slide, &slide, &params.base_url))
		.collect();
	if !featured.is_empty() {
		// The app misreads bracketed aspect ratios inside attribute selectors.
		let value = if html
			.select("a.splide__slide > div")
			.is_some_and(|mut slides| {
				slides.any(|slide| {
					slide
						.attr("class")
						.is_some_and(|class| class.contains("aspect-[2/1]"))
				})
			}) {
			HomeComponentValue::ImageScroller {
				links: featured.into_iter().map(Link::from).collect(),
				auto_scroll_interval: Some(5.0),
				width: Some(400),
				height: Some(200),
			}
		} else {
			HomeComponentValue::Scroller {
				entries: featured.into_iter().map(Link::from).collect(),
				listing: None,
			}
		};
		components.push(HomeComponent {
			title: None,
			subtitle: None,
			value,
		});
	}

	for heading in html.select("h2").into_iter().flatten() {
		let Some(title) = heading.text() else {
			continue;
		};
		// Mobile layouts repeat rows; bulk discounts only sell paid chapters.
		if components
			.iter()
			.any(|component| component.title.as_ref() == Some(&title))
			|| title == "Bulk Discounted Series"
			|| params.hidden_rows.contains(&title.as_str())
		{
			continue;
		}
		let Some(section) = section(
			&heading,
			".latest-poster, .editor-pick-button, button[title]",
		) else {
			continue;
		};
		let value = if section.select_first(".editor-pick-button").is_some() {
			let entries: Vec<Manga> = section
				.select(".editor-pick-button")
				.map(|picks| picks.filter_map(|pick| editor_pick(&pick)).collect())
				.unwrap_or_default();
			if entries.is_empty() {
				continue;
			}
			HomeComponentValue::BigScroller {
				entries,
				auto_scroll_interval: None,
			}
		} else if title == "Latest Updates" {
			let entries: Vec<MangaWithChapter> = section
				.select(".latest-poster")
				.into_iter()
				.flatten()
				.filter_map(|poster| newest_chapter(&poster, &params.base_url))
				.collect();
			if entries.is_empty() {
				continue;
			}
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries,
				listing: None,
			}
		} else {
			// Pinned Series shares the latest row's posters
			let entries: Vec<Link> = section
				.select("button[title], .latest-poster")
				.into_iter()
				.flatten()
				.filter(|card| {
					card.parent()
						.is_none_or(|parent| !parent.has_class("splide__slide--clone"))
				})
				.filter_map(|card| {
					manga_from_link(
						&card.select_first("a[href*='/series/']")?,
						&card,
						&params.base_url,
					)
				})
				.map(Link::from)
				.collect();
			if entries.is_empty() {
				continue;
			}
			HomeComponentValue::Scroller {
				entries,
				listing: None,
			}
		};
		components.push(HomeComponent {
			title: Some(title),
			subtitle: None,
			value,
		});
	}

	HomeLayout { components }
}

pub fn parse_home_v2(params: &Params, html: &Document) -> HomeLayout {
	let show_locked = settings::show_locked();
	let mut components: Vec<HomeComponent> = Vec::new();
	for section in html.select("section").into_iter().flatten() {
		let Some(title) = section
			.select_first("h2")
			.and_then(|heading| heading.text())
			.map(|title| title.trim().to_string())
		else {
			continue;
		};
		// Editor's Choice repeats for the mobile layout
		if components
			.iter()
			.any(|component| component.title.as_ref() == Some(&title))
			|| params.hidden_rows.contains(&title.as_str())
		{
			continue;
		}
		let Some(section) = section_cards(html, section) else {
			continue;
		};
		let value = if section.select_first("article").is_some() {
			let entries: Vec<MangaWithChapter> = section
				.select("article")
				.into_iter()
				.flatten()
				.filter_map(|card| recent_chapter(&card, &params.base_url, show_locked))
				.collect();
			if entries.is_empty() {
				continue;
			}
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries,
				listing: None,
			}
		} else {
			let entries: Vec<Link> = section
				.select("a[data-slide-card], a[data-ec-card], a.group[href]")
				.into_iter()
				.flatten()
				.filter(|card| card.attr("data-ec-clone").is_none())
				.filter_map(|card| manga_from_card(&card, &params.base_url))
				.map(Link::from)
				.collect();
			if entries.is_empty() && title != "Most Reviewed Series" {
				continue;
			}
			HomeComponentValue::Scroller {
				entries,
				listing: None,
			}
		};
		components.push(HomeComponent {
			title: Some(title),
			subtitle: None,
			value,
		});
	}
	HomeLayout { components }
}

// One page per Page section, in order
pub fn parse_home_v2_rows(
	params: &Params,
	html: &Document,
	pages: &[Option<Document>],
) -> HomeLayout {
	let show_locked = settings::show_locked();
	let mut pages = pages.iter();
	let components = params
		.home_rows
		.iter()
		.filter_map(|(title, feed, layout)| {
			let section = match feed {
				Feed::Heading => v2_section(html, title)?,
				Feed::Under(heading) => v2_section(html, heading)?,
				Feed::Page(_) => pages.next()?.as_ref()?.select_first("body")?,
				Feed::Featured | Feed::Tab(_) => return None,
			};
			let value = match layout {
				Layout::Chapters => {
					let entries: Vec<MangaWithChapter> = section
						.select("article")?
						.filter_map(|card| recent_chapter(&card, &params.base_url, show_locked))
						.collect();
					(!entries.is_empty()).then_some(HomeComponentValue::MangaChapterList {
						page_size: Some(5),
						entries,
						listing: None,
					})?
				}
				Layout::Big => {
					let entries = v2_cards(&section, &params.base_url, big_card);
					(!entries.is_empty()).then_some(HomeComponentValue::BigScroller {
						entries,
						auto_scroll_interval: None,
					})?
				}
				Layout::Ranked(page_size) => {
					let entries = v2_cards(&section, &params.base_url, manga_from_card);
					(!entries.is_empty()).then_some(HomeComponentValue::MangaList {
						ranking: true,
						page_size: Some(*page_size),
						entries: entries.into_iter().map(Link::from).collect(),
						listing: None,
					})?
				}
				Layout::Row => {
					let entries = v2_cards(&section, &params.base_url, manga_from_card);
					(!entries.is_empty()).then_some(HomeComponentValue::Scroller {
						entries: entries.into_iter().map(Link::from).collect(),
						listing: None,
					})?
				}
			};
			Some(HomeComponent {
				title: Some(String::from(*title)),
				subtitle: None,
				value,
			})
		})
		.collect();
	HomeLayout { components }
}

// Editor's Choice repeats for the mobile layout, so the first section wins
fn v2_section(html: &Document, heading: &str) -> Option<Element> {
	let section = html.select("section")?.find(|section| {
		section
			.select_first("h2")
			.and_then(|title| title.text())
			.is_some_and(|title| title.trim().eq_ignore_ascii_case(heading))
	})?;
	section_cards(html, section)
}

// Some layouts put the cover grid immediately after its heading section.
fn section_cards(html: &Document, section: Element) -> Option<Element> {
	if section.id().as_deref() == Some("home-newly-added")
		&& section.select_first("a.group[href]").is_none()
	{
		return html.select_first("#home-newly-added + #series-grid");
	}
	Some(section)
}

fn v2_cards(
	section: &Element,
	base_url: &str,
	parse: fn(&Element, &str) -> Option<Manga>,
) -> Vec<Manga> {
	let mut entries: Vec<Manga> = Vec::new();
	let cards = section
		.select("a[data-slide-card], a[data-ec-card], a.group[href]")
		.into_iter()
		.flatten()
		.filter(|card| card.attr("data-ec-clone").is_none())
		.filter_map(|card| parse(&card, base_url));
	for manga in cards {
		if !entries.iter().any(|entry| entry.key == manga.key) {
			entries.push(manga);
		}
	}
	entries
}

// Featured cards list genres, or the type then genres; newly added ones also name the author
fn big_card(card: &Element, base_url: &str) -> Option<Manga> {
	let mut manga = manga_from_card(card, base_url)?;
	manga.description = card
		.select_first("p")
		.and_then(|description| description.text())
		.map(|description| description.trim().into())
		.filter(|description: &String| !description.is_empty());
	let labels: Vec<String> = match card
		.select_first(".slider6-meta")
		.and_then(|meta| meta.text())
	{
		Some(meta) => meta.split(" · ").map(String::from).collect(),
		None => card
			.select("span.rounded-full")
			.into_iter()
			.flatten()
			.filter_map(|label| label.text())
			.collect(),
	};
	let tags = tags(labels.into_iter());
	manga.content_rating = content_rating(tags.iter().map(String::as_str));
	manga.tags = (!tags.is_empty()).then_some(tags);
	manga.authors = card
		.select("div")
		.into_iter()
		.flatten()
		.find_map(|row| {
			let mut cells = row.children();
			if cells.next()?.text()?.trim() != "Author:" {
				return None;
			}
			cells.next()?.text()
		})
		.and_then(|author| names(&author));
	Some(manga)
}

// One tab page per Tab section, in order
pub fn parse_home_livewire(
	params: &Params,
	html: &Document,
	sections: &[Section],
	tabs: Vec<Option<Document>>,
) -> HomeLayout {
	let show_locked = settings::show_locked();
	let mut tabs = tabs.into_iter();
	let components = sections
		.iter()
		.filter_map(|(title, feed, layout)| {
			let cards = match feed {
				// The carousel's classes differ by site
				Feed::Featured => {
					html.select("section[data-home-section=slider] a[href*='/series/']")
				}
				Feed::Heading | Feed::Under(_) => {
					let name = match feed {
						Feed::Under(name) => name,
						_ => title,
					};
					let heading = html.select("h2")?.find(|heading| {
						heading
							.text()
							.is_some_and(|text| text.trim().eq_ignore_ascii_case(name))
					})?;
					let section = section(&heading, "a[href*='/series/']")?;
					if matches!(layout, Layout::Chapters) {
						section.select(".latest-poster")
					} else {
						// Today, weekly and monthly rankings
						section
							.select_first("[x-show*=weekly]")
							.unwrap_or(section)
							.select("a[href*='/series/']")
					}
				}
				Feed::Tab(_) => {
					let page = tabs.next().flatten()?;
					if matches!(layout, Layout::Chapters) {
						page.select(".latest-poster")
					} else {
						page.select(".latest-poster a[href*='/series/']")
					}
				}
				Feed::Page(_) => return None,
			}?;
			Some(HomeComponent {
				title: Some(String::from(*title)),
				subtitle: None,
				value: livewire_value(layout, cards, &params.base_url, show_locked)?,
			})
		})
		.collect();
	HomeLayout { components }
}

fn livewire_value(
	layout: &Layout,
	cards: impl Iterator<Item = Element>,
	base_url: &str,
	show_locked: bool,
) -> Option<HomeComponentValue> {
	if matches!(layout, Layout::Chapters) {
		let entries: Vec<MangaWithChapter> = cards
			.filter_map(|poster| latest_chapter(&poster, base_url, show_locked))
			.collect();
		return (!entries.is_empty()).then_some(HomeComponentValue::MangaChapterList {
			page_size: Some(5),
			entries,
			listing: None,
		});
	}
	let entries = cover_links(cards, base_url);
	if entries.is_empty() {
		return None;
	}
	Some(match layout {
		Layout::Ranked(page_size) => HomeComponentValue::MangaList {
			ranking: true,
			page_size: Some(*page_size),
			entries,
			listing: None,
		},
		_ => HomeComponentValue::Scroller {
			entries,
			listing: None,
		},
	})
}

fn cover_links(links: impl Iterator<Item = Element>, base_url: &str) -> Vec<Link> {
	let mut entries: Vec<Manga> = Vec::new();
	for manga in links.filter_map(|link| manga_from_cover_link(&link, base_url)) {
		if !entries.iter().any(|entry| entry.key == manga.key) {
			entries.push(manga);
		}
	}
	entries.into_iter().map(Link::from).collect()
}

fn latest_chapter(poster: &Element, base_url: &str, show_locked: bool) -> Option<MangaWithChapter> {
	let manga = manga_from_cover_link(&poster.select_first("a[href*='/series/']")?, base_url)?;
	let (link, locked) = poster.select("a[href*='/read/']")?.find_map(|link| {
		let locked = link.select_first("img[alt=VIP], img[alt=Coin]").is_some();
		(show_locked || !locked).then_some((link, locked))
	})?;
	let (chapter_number, title) = chapter_parts(&link.attr("title")?);
	Some(MangaWithChapter {
		manga,
		chapter: Chapter {
			key: livewire_path(&link.attr("href")?, base_url),
			title,
			chapter_number,
			date_uploaded: link
				.select_first("span.text-xs")
				.and_then(|date| date.text())
				.and_then(|date| chapter_date(&date)),
			locked,
			..Default::default()
		},
	})
}

// Stop before another row so empty sections cannot absorb the whole page.
fn section(heading: &Element, cards: &str) -> Option<Element> {
	let title = heading.text();
	let mut node = heading.parent();
	for _ in 0..3 {
		let element = node?;
		if element
			.select("h2")
			.is_some_and(|mut headings| headings.any(|other| other.text() != title))
		{
			return None;
		}
		if element.select_first(cards).is_some() {
			return Some(element);
		}
		node = element.parent();
	}
	None
}

// These cards use a scripted data-id link and a base64 description.
fn editor_pick(pick: &Element) -> Option<Manga> {
	let description = pick
		.attr("data-description")
		.and_then(|encoded| STANDARD.decode(encoded).ok())
		.and_then(|bytes| String::from_utf8(bytes).ok())
		.map(|text| text.trim().into())
		.filter(|text: &String| !text.is_empty());
	Some(Manga {
		key: format!("/series/{}/", pick.attr("data-id")?),
		title: pick
			.attr("title")
			.filter(|title| !title.trim().is_empty())?
			.trim()
			.into(),
		cover: pick
			.attr("data-img")
			.map(|image| format!("https://wsrv.nl/?w=600&url=cdn.meowing.org/uploads/{image}")),
		description,
		..Default::default()
	})
}

fn newest_chapter(poster: &Element, base_url: &str) -> Option<MangaWithChapter> {
	let chapter = poster
		.select("a[href*='/chapter/']")?
		.find_map(|link| chapter_from_link(&link, base_url))?;
	Some(MangaWithChapter {
		manga: manga_from_link(
			&poster.select_first("a[href*='/series/']")?,
			poster,
			base_url,
		)?,
		chapter,
	})
}

fn recent_chapter(card: &Element, base_url: &str, show_locked: bool) -> Option<MangaWithChapter> {
	let series = card.select_first("h2 a")?;
	let (link, locked) = card.select("a.ru-row")?.find_map(|link| {
		let locked = link.attr("data-ch-locked").as_deref() == Some("1");
		(show_locked || !locked).then_some((link, locked))
	})?;
	let (chapter_number, title) = chapter_parts(&link.select_first("span")?.text()?);
	let time = link.select_first("time");
	Some(MangaWithChapter {
		manga: Manga {
			key: series.attr("href")?.strip_prefix_or_self(base_url).into(),
			title: series.text()?.trim().into(),
			cover: card
				.select_first("img")
				.and_then(|image| image.attr("data-src")),
			..Default::default()
		},
		chapter: Chapter {
			key: link.attr("href")?.strip_prefix_or_self(base_url).into(),
			title,
			chapter_number,
			// The shown date is relative; the attribute is exact
			date_uploaded: time
				.as_ref()
				.and_then(|time| time.attr("datetime"))
				.and_then(|date| {
					parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ssXXX", "en_US_POSIX", "UTC")
				})
				.or_else(|| chapter_date(&time?.text()?)),
			locked,
			..Default::default()
		},
	})
}
