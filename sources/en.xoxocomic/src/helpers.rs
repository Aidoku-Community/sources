use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, HomePartialResult, Manga, MangaPageResult,
	Result,
	alloc::{String, Vec},
	imports::{
		html::{Document, Element},
		std::{parse_date, send_partial_result},
	},
	prelude::*,
};
use wpcomics::Params;

/// The filters the site can't apply itself.
#[derive(Default)]
pub struct Wanted {
	/// A genre page's address, such as `horror-comic`.
	genre: Option<String>,
	/// `Ongoing` or `Completed`.
	status: Option<&'static str>,
}

impl Wanted {
	/// Outside a text search the genre is already part of the address.
	pub fn new(searching: bool, filters: &[FilterValue]) -> Self {
		let mut wanted = Self::default();
		for filter in filters {
			if let FilterValue::Select { id, value } = filter {
				match (id.as_str(), value.as_str()) {
					("genre", genre) if searching && !genre.is_empty() => {
						wanted.genre = Some(genre.into())
					}
					("status", "1") => wanted.status = Some("Ongoing"),
					("status", "2") => wanted.status = Some("Completed"),
					_ => {}
				}
			}
		}
		wanted
	}

	fn is_empty(&self) -> bool {
		self.genre.is_none() && self.status.is_none()
	}

	/// `details` are the lines of a list entry's pop-up, such as `Status: Ongoing`.
	pub fn matches(&self, details: &[String]) -> bool {
		let value = |label: &str| {
			details
				.iter()
				.find_map(|line| line.strip_prefix(label))
				.map(str::trim)
		};
		self.status
			.is_none_or(|status| value("Status:") == Some(status))
			&& self.genre.as_deref().is_none_or(|genre| {
				value("Genres:")
					.is_some_and(|names| names.split(',').any(|name| genre_page(name) == genre))
			})
	}
}

/// `Movies & TV` -> `movies-tv-comic`
fn genre_page(name: &str) -> String {
	let words: Vec<String> = name
		.split_whitespace()
		.filter(|word| *word != "&")
		.map(str::to_lowercase)
		.collect();
	format!("{}-comic", words.join("-"))
}

fn details(cell: &Element) -> Vec<String> {
	cell.select("div.message_main p")
		.map(|lines| lines.filter_map(|line| line.text()).collect())
		.unwrap_or_default()
}

/// A page of a grid or list, narrowed to what was asked for.
pub fn parse_list(html: &Document, params: &Params, wanted: &Wanted) -> Result<MangaPageResult> {
	let mut entries: Vec<Manga> = Vec::new();
	let mut described = false;
	let mut found = false;
	for cell in html.select(params.manga_cell).into_iter().flatten() {
		let Some(link) = cell.select_first(params.manga_cell_url) else {
			continue;
		};
		let key = link.attr("abs:href").map(|url| manga_key(&url));
		let (Some(key), Some(title)) = (key, link.text()) else {
			continue;
		};
		if key.is_empty() || title.is_empty() {
			continue;
		}
		found = true;
		if !wanted.is_empty() {
			let details = details(&cell);
			described |= !details.is_empty();
			if !wanted.matches(&details) {
				continue;
			}
		}
		// Daily Updates repeats a series that has more than one new issue.
		if entries.iter().any(|entry| entry.key == key) {
			continue;
		}
		entries.push(Manga {
			key,
			title,
			cover: cell
				.select_first(params.manga_cell_image)
				.and_then(|img| img.attr(params.manga_cell_image_attr)),
			..Default::default()
		});
	}
	if found && !wanted.is_empty() && !described {
		bail!("These results don't say their genre or status. Clear the filters.");
	}
	Ok(MangaPageResult {
		entries,
		has_next_page: html.select_first(params.next_page).is_some(),
	})
}

/// `https://xoxocomic.com/comic/slug/...` -> `slug`
pub fn manga_key(url: &str) -> String {
	url.split_once("/comic/")
		.and_then(|(_, path)| path.split(['/', '?', '#']).next())
		.unwrap_or_default()
		.into()
}

/// `https://xoxocomic.com/comic/slug/issue-1/123` -> `issue-1/123`
pub fn chapter_key(url: &str) -> Option<String> {
	let (_, path) = url.split_once("/comic/")?;
	let (_, key) = path.split(['?', '#']).next()?.split_once('/')?;
	let key = key.trim_end_matches('/');
	(!key.is_empty()).then(|| key.into())
}

/// A series or issue link. The reader's "all pages" suffix isn't part of an issue key.
pub fn deep_link(url: &str) -> Option<DeepLinkResult> {
	let manga_key = manga_key(url);
	if manga_key.is_empty() {
		return None;
	}
	Some(match chapter_key(url) {
		Some(key) => DeepLinkResult::Chapter {
			manga_key,
			key: key.strip_suffix("/all").map(String::from).unwrap_or(key),
		},
		None => DeepLinkResult::Manga { key: manga_key },
	})
}

/// Only regular issues get a number, so annuals and specials don't collide with them.
pub fn issue_number(title: &str) -> Option<f32> {
	let (_, number) = title.rsplit_once("Issue #")?;
	number.split_whitespace().next()?.parse().ok()
}

/// The site joins several authors with " - " and writes "Updating" for none.
pub fn split_authors(authors: Vec<String>) -> Vec<String> {
	authors
		.iter()
		.flat_map(|line| line.split(" - "))
		.map(str::trim)
		.filter(|name| !name.is_empty() && *name != "Updating")
		.map(String::from)
		.collect()
}

/// One page of a series' issue list, and the address of the next page.
pub fn parse_chapters(html: &Document) -> (Vec<Chapter>, Option<String>) {
	let chapters = html
		.select("div.list-chapter li.row:not(.heading)")
		.map(|rows| {
			rows.filter_map(|row| {
				let link = row.select_first("a")?;
				let url = link.attr("abs:href")?;
				let title = link.text()?;
				Some(Chapter {
					key: chapter_key(&url)?,
					chapter_number: issue_number(&title),
					date_uploaded: row
						.select_first("div.col-xs-3")
						.and_then(|el| el.text())
						.and_then(|date| parse_date(date, "MM/dd/yyyy")),
					title: Some(title),
					url: Some(url),
					..Default::default()
				})
			})
			.collect()
		})
		.unwrap_or_default();
	let next = html
		.select_first("ul.pagination a[rel=next]")
		.and_then(|el| el.attr("abs:href"));
	(chapters, next)
}

/// Shows a layout while the source keeps working on it.
pub fn publish(layout: HomeLayout) -> Result<HomeLayout> {
	let partial = HomePartialResult::Layout(layout);
	send_partial_result(&partial);
	let HomePartialResult::Layout(layout) = partial else {
		bail!("Home layout was lost");
	};
	Ok(layout)
}
