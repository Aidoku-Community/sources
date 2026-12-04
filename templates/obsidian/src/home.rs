use crate::{
	Params, Row, SORTS,
	helpers::{check_response, content_rating, manga_slug, request, status, tag_name, tags},
	imp::browse_query,
	models::Series,
	rsc, settings,
};
use aidoku::{
	HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing, Manga,
	MangaStatus, Result,
	alloc::{String, Vec, collections::BTreeSet, string::ToString, vec},
	imports::{
		html::{Document, Element},
		net::Request,
		std::send_partial_result,
	},
	prelude::*,
};

struct Slides {
	item: &'static str,
	description: Option<&'static str>,
	genres: Option<&'static str>,
	badges: &'static str,
}

// Its style classes carry a build hash, so it matches on the end of a class name.
const CAROUSEL: Slides = Slides {
	item: "a[class*=_slide][href]",
	description: Some("p"),
	genres: None,
	badges: "[class$=_badge], [class$=_status]",
};

const HERO_SLIDES: Slides = Slides {
	item: "section.hero3 a.h3slide",
	description: None,
	genres: Some(".h3gen"),
	badges: ".chip",
};

// The site cuts slide descriptions at this many characters, mid-word.
const SLIDE_DESCRIPTION_LIMIT: usize = 400;

fn text(element: &Element, selector: &str) -> Option<String> {
	element
		.select_first(selector)?
		.text()
		.filter(|text| !text.is_empty())
}

fn slide_description(text: String) -> String {
	if text.chars().count() < SLIDE_DESCRIPTION_LIMIT {
		return text;
	}
	let end = text
		.trim_end()
		.rfind(char::is_whitespace)
		.unwrap_or(text.len());
	format!("{}…", text[..end].trim_end())
}

fn cover(element: &Element) -> Option<String> {
	element
		.select_first("img[src]")
		.and_then(|image| image.attr("src"))
		.or_else(|| {
			// A parser that runs scripts reads <noscript> as plain text.
			let fallback = element.select_first("noscript")?;
			let markup = fallback.text().or_else(|| fallback.html())?;
			let start = markup.find("src=\"")? + 5;
			let end = markup[start..].find('"')?;
			Some(markup[start..start + end].replace("&amp;", "&"))
		})
}

fn card(element: &Element, title: Option<&str>) -> Option<Manga> {
	let href = match element.attr("href") {
		Some(href) => href,
		None => element.select_first("a[href*='/manga/']")?.attr("href")?,
	};
	let key = manga_slug(&href[href.find("/manga/")?..])?;
	let title = title.and_then(|title| text(element, title)).or_else(|| {
		element
			.select_first("img[alt]")?
			.attr("alt")
			.map(|alt| alt.trim_end_matches(" cover").trim().to_string())
			.filter(|alt| !alt.is_empty())
	})?;
	Some(Manga {
		cover: cover(element),
		key,
		title,
		..Default::default()
	})
}

fn slide(element: &Element, slides: &Slides) -> Option<Manga> {
	let mut manga = card(element, Some("h2"))?;
	let mut series_type = None;
	let mut status_badge = None;
	// Some layouts set the badges in capitals.
	for badge in element
		.select(slides.badges)
		.into_iter()
		.flatten()
		.filter_map(|badge| badge.text())
		.map(|badge| badge.to_lowercase())
	{
		let badge_status = status(Some(&badge));
		if badge_status != MangaStatus::Unknown {
			manga.status = badge_status;
			status_badge = Some(badge);
		} else if badge.parse::<f32>().is_err() {
			series_type = Some(badge);
		}
	}
	let genres: Vec<String> = slides
		.genres
		.and_then(|genres| text(element, genres))
		.iter()
		.flat_map(|genres| genres.split([',', '·']))
		.map(String::from)
		.collect();
	let mut tags = tags(series_type.as_deref(), &genres);
	manga.content_rating = content_rating(&tags);
	if let Some(badge) = status_badge {
		tags.insert(0, tag_name(&badge));
	}
	manga.tags = (!tags.is_empty()).then_some(tags);
	manga.description = slides
		.description
		.and_then(|description| text(element, description))
		.map(slide_description);
	Some(manga)
}

fn unique(entries: impl Iterator<Item = Manga>) -> Vec<Manga> {
	let mut keys = BTreeSet::new();
	entries
		.filter(|manga| keys.insert(manga.key.clone()))
		.collect()
}

fn select(page: Option<&Document>, selector: &str) -> Vec<Element> {
	page.and_then(|page| page.select(selector))
		.into_iter()
		.flatten()
		.collect()
}

fn big_scroller(entries: Vec<Manga>) -> Option<HomeComponentValue> {
	(!entries.is_empty()).then_some(HomeComponentValue::BigScroller {
		entries,
		auto_scroll_interval: Some(5.0),
	})
}

fn heading(row: &Row) -> Option<String> {
	match row {
		Row::Carousel | Row::HeroSlides => None,
		Row::Trending(name)
		| Row::MostPopular(name)
		| Row::Tiles(name, _)
		| Row::Picks(name)
		| Row::Latest(name) => Some((*name).into()),
	}
}

fn featured(
	page: Option<&Document>,
	selectors: &Slides,
	slides: &mut Vec<Manga>,
) -> Option<HomeComponentValue> {
	let entries = unique(
		select(page, selectors.item)
			.iter()
			.filter_map(|element| slide(element, selectors)),
	);
	slides.extend(entries.iter().cloned());
	big_scroller(entries)
}

fn scroller(
	page: Option<&Document>,
	item: &str,
	title: Option<&str>,
) -> Option<HomeComponentValue> {
	let entries: Vec<Link> = unique(
		select(page, item)
			.iter()
			.filter_map(|element| card(element, title)),
	)
	.into_iter()
	.map(Link::from)
	.collect();
	(!entries.is_empty()).then_some(HomeComponentValue::Scroller {
		entries,
		listing: None,
	})
}

pub fn layout(
	params: &Params,
	page: Option<&Document>,
	mut latest: Vec<Series>,
	show_locked: bool,
) -> Vec<HomeComponent> {
	let mut slides: Vec<Manga> = Vec::new();
	let mut components = Vec::new();
	for row in params.home_rows {
		let value = match row {
			Row::Carousel => featured(page, &CAROUSEL, &mut slides),
			Row::HeroSlides => featured(page, &HERO_SLIDES, &mut slides),
			Row::Trending(_) => scroller(page, "a[class*=_trendItem]", Some("[class$=_t]")),
			Row::MostPopular(_) => scroller(page, "a.pop-item", Some(".cap")),
			// Top Rated headings start with a screen-reader "Rank N:", so tiles take the alt text.
			Row::Tiles(_, id) => scroller(page, &format!("#{id} article.tile"), None),
			Row::Picks(_) => big_scroller(unique(
				page.map(rsc::picks)
					.unwrap_or_default()
					.into_iter()
					.map(|pick| {
						let mut manga = Manga::from(pick);
						// Picks name their genres by reference to the slide of the same series.
						if let Some(slide) = slides.iter().find(|slide| slide.key == manga.key) {
							manga.tags.clone_from(&slide.tags);
							manga.content_rating = slide.content_rating;
							manga.status = slide.status;
						}
						manga
					}),
			)),
			Row::Latest(name) => {
				let entries: Vec<_> = core::mem::take(&mut latest)
					.into_iter()
					.filter_map(|series| series.into_latest(show_locked))
					.collect();
				(!entries.is_empty()).then(|| HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries,
					listing: Some(Listing {
						id: SORTS[0].into(),
						name: (*name).into(),
						..Default::default()
					}),
				})
			}
		};
		if let Some(value) = value {
			components.push(HomeComponent {
				title: heading(row),
				subtitle: None,
				value,
			});
		}
	}
	components
}

pub fn get_home(params: &Params) -> Result<HomeLayout> {
	let base_url = params.base_url;
	send_partial_result(&HomePartialResult::Layout(HomeLayout {
		components: params
			.home_rows
			.iter()
			.map(|row| HomeComponent {
				title: heading(row),
				subtitle: None,
				value: match row {
					Row::Carousel | Row::HeroSlides | Row::Picks(_) => {
						HomeComponentValue::empty_big_scroller()
					}
					Row::Trending(_) | Row::MostPopular(_) | Row::Tiles(..) => {
						HomeComponentValue::empty_scroller()
					}
					Row::Latest(_) => HomeComponentValue::empty_manga_chapter_list(),
				},
			})
			.collect(),
	}));

	let home_url = format!("{base_url}/");
	let latest_url = format!("{base_url}/api/v1/manga?{}", browse_query(None, 0, vec![]));
	let mut failure = None;
	let mut responses =
		Request::send_all([Request::get(&home_url)?, request(params, &latest_url)?]).into_iter();
	let page = responses.next().and_then(|response| {
		response
			.map_err(Into::into)
			.and_then(|response| check_response(response, &home_url))
			.and_then(|response| Ok(response.get_html()?))
			.map_err(|error| failure = Some(error))
			.ok()
	});
	let latest = responses
		.next()
		.and_then(|response| {
			response
				.map_err(Into::into)
				.and_then(|response| check_response(response, &latest_url))
				.and_then(|response| response.get_json_owned::<Vec<Series>>())
				.map_err(|error| failure = Some(error))
				.ok()
		})
		.unwrap_or_default();

	let components = layout(params, page.as_ref(), latest, settings::show_locked());
	if components.is_empty() {
		return Err(failure.unwrap_or_else(|| error!("No home sections")));
	}
	Ok(HomeLayout { components })
}
