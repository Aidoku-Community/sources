use crate::{
	LoadMoreStrategy, Params,
	models::{LockData, LockScript, LockStatus},
};
use aidoku::{
	FilterValue, Result,
	alloc::{String, string::ToString, vec::Vec},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoadMoreDetection {
	Pending,
	True,
	False,
}

// wasm is run single-threaded, so this should be safe
static mut LOAD_MORE_DETECTION: LoadMoreDetection = LoadMoreDetection::Pending;

pub fn should_use_load_more(params: &Params) -> bool {
	match params.use_load_more_request {
		LoadMoreStrategy::Always => true,
		LoadMoreStrategy::Never => false,
		LoadMoreStrategy::AutoDetect => unsafe { LOAD_MORE_DETECTION == LoadMoreDetection::True },
	}
}

pub fn detect_load_more(params: &Params, document: &Document) {
	if params.use_load_more_request == LoadMoreStrategy::AutoDetect
		&& unsafe { LOAD_MORE_DETECTION == LoadMoreDetection::Pending }
	{
		let result = document.select_first("nav.navigation-ajax").is_some();
		unsafe {
			LOAD_MORE_DETECTION = if result {
				LoadMoreDetection::True
			} else {
				LoadMoreDetection::False
			}
		};
	}
}

pub trait ElementImageAttr {
	fn img_attr(&self, use_style: bool) -> Option<String>;
}

impl ElementImageAttr for Element {
	fn img_attr(&self, use_style: bool) -> Option<String> {
		let style_url = || {
			self.attr("style")
				.and_then(|s| extract_between(&s, "url(", ")").map(|s| s.into()))
		};
		// A relative lazy path (`thumb/x.webp`) points at a CDN, not this host, and `data-backup`
		// holds the real image when `src` is repeated with a placeholder.
		let fallback = || {
			self.attr("data-src")
				.or_else(|| self.attr("data-lazy-src"))
				.filter(|url| {
					let url = url.trim_start();
					url.starts_with("http") || url.starts_with("//")
				})
				.or_else(|| self.attr("data-backup"))
				.or_else(|| {
					self.attr("srcset").and_then(|srcset| {
						srcset
							.split(',')
							.filter_map(|candidate| {
								let mut parts = candidate.split_whitespace();
								let url = parts.next()?;
								let width = parts
									.next()
									.and_then(|w| w.strip_suffix('w')?.parse::<u32>().ok())
									.unwrap_or(0);
								Some((width, url))
							})
							.max_by_key(|(width, _)| *width)
							.map(|(_, url)| url.into())
					})
				})
				.or_else(|| self.attr("data-cfsrc"))
				.or_else(|| self.attr("src"))
				.map(|s| s.trim().into())
		};
		if use_style {
			style_url().or_else(fallback)
		} else {
			fallback()
		}
	}
}

pub fn find_first_f32(s: &str) -> Option<f32> {
	let mut num = String::new();
	let mut found_digit = false;
	let mut dot_found = false;

	for c in s.chars() {
		if c.is_ascii_digit() {
			num.push(c);
			found_digit = true;
		} else if c == '.' && found_digit && !dot_found {
			num.push(c);
			dot_found = true;
		} else if found_digit {
			break;
		}
	}

	if found_digit {
		num.parse::<f32>().ok()
	} else {
		None
	}
}

pub fn extract_between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
	s.find(start).and_then(|start_idx| {
		let after_start = &s[start_idx + start.len()..];
		after_start.find(end).map(|end_idx| &after_start[..end_idx])
	})
}

// The sort filter's values in order, which listings also name.
pub const SORTS: [&str; 7] = [
	"",
	"latest",
	"alphabet",
	"rating",
	"trending",
	"views",
	"new-manga",
];

pub fn get_search_request(
	params: &Params,
	query: Option<String>,
	page: i32,
	filters: Vec<FilterValue>,
) -> Result<Request> {
	let browse = !params.browse_path.is_empty()
		&& query.is_none()
		&& filters
			.iter()
			.all(|filter| matches!(filter, FilterValue::Sort { .. }));
	let mut qs = QueryParameters::new();
	qs.push("s", Some(&query.unwrap_or_default()));
	qs.push("post_type", Some("wp-manga"));
	let mut adult = crate::settings::adult_content();
	for filter in filters {
		match filter {
			FilterValue::Text { id, value } => qs.push(&id, Some(&value)),
			FilterValue::Select { id, value } if id == "adult" && !value.is_empty() => {
				adult = value;
			}
			FilterValue::Sort { id, index, .. } => {
				let value = usize::try_from(index)
					.ok()
					.and_then(|index| SORTS.get(index))
					.copied()
					.unwrap_or_default();
				qs.push(&id, Some(value));
			}
			FilterValue::Select { id, value } if !value.is_empty() => {
				qs.push(&id, Some(&value));
			}
			FilterValue::MultiSelect { id, included, .. } => {
				for tag in included {
					qs.push(&id, Some(&tag));
				}
			}
			_ => {}
		}
	}
	// "all" lifts the setting.
	if !adult.is_empty() && adult != "all" {
		qs.push("adult", Some(&adult));
	}
	let page = (params.search_page)(page);
	// A page given as a query parameter (`?page=2`) carries its own `?`.
	let separator = match (qs.is_empty(), page.contains('?')) {
		(true, _) => "",
		(false, true) => "&",
		(false, false) => "?",
	};
	let path = if browse { &params.browse_path } else { "" };
	let url = format!("{}/{path}{page}{separator}{qs}", params.base_url);
	Ok(Request::get(url)?)
}

pub fn get_search_load_more_request(
	params: &Params,
	query: Option<String>,
	page: i32,
	filters: Vec<FilterValue>,
) -> Result<Request> {
	let mut qs = QueryParameters::new();
	qs.push("action", Some("madara_load_more"));
	qs.push("page", Some(&(page - 1).to_string()));
	qs.push("template", Some("madara-core/content/content-search"));
	qs.push("vars[paged]", Some("1"));
	qs.push("vars[template]", Some("archive"));
	qs.push("vars[sidebar]", Some("right"));
	qs.push("vars[post_type]", Some("wp-manga"));
	qs.push("vars[post_status]", Some("publish"));
	qs.push("vars[manga_archives_item_layout]", Some("big_thumbnail"));
	if params.filter_non_manga_items {
		qs.push("vars[meta_query][0][key]", Some("_wp_manga_chapter_type"));
		qs.push("vars[meta_query][0][value]", Some("manga"));
	}
	if query.is_some() {
		qs.push("vars[s]", query.as_deref());
	}

	let mut meta_query_idx = if params.filter_non_manga_items { 1 } else { 0 };
	let mut tax_query_idx = 0;
	let mut adult = crate::settings::adult_content();

	for filter in filters {
		match filter {
			FilterValue::Text { id, value } => {
				qs.push(
					&format!("vars[tax_query][{tax_query_idx}][taxonomy]"),
					Some(&format!("wp-manga-{id}")),
				);
				qs.push(
					&format!("vars[tax_query][{tax_query_idx}][field]"),
					Some("name"),
				);
				qs.push(
					&format!("vars[tax_query][{tax_query_idx}][terms]"),
					Some(&value),
				);
				tax_query_idx += 1;
			}
			FilterValue::Sort {
				index, ascending, ..
			} => {
				let asc = if ascending { "ASC" } else { "DESC" };
				match index {
					0 => continue,
					1 => {
						// latest
						qs.push("vars[orderby]", Some("meta_value_num"));
						qs.push("vars[meta_key]", Some("_latest_update"));
						qs.push("vars[order]", Some(asc));
					}
					2 => {
						// alphabet
						qs.push("vars[orderby]", Some("post_title"));
						qs.push("vars[order]", Some(if ascending { "DESC" } else { "ASC" }));
					}
					3 => {
						// rating
						qs.push("vars[orderby][query_average_reviews]", Some(asc));
						qs.push("vars[orderby][query_total_reviews]", Some(asc));
					}
					4 => {
						// trending
						qs.push("vars[orderby]", Some("meta_value_num"));
						qs.push("vars[meta_key]", Some("_wp_manga_week_views_value"));
						qs.push("vars[order]", Some(asc));
					}
					5 => {
						// views
						qs.push("vars[orderby]", Some("meta_value_num"));
						qs.push("vars[meta_key]", Some("_wp_manga_views"));
						qs.push("vars[order]", Some(asc));
					}
					6 => {
						// new
						qs.push("vars[orderby]", Some("date"));
						qs.push("vars[order]", Some(asc));
					}
					_ => continue,
				};
			}
			FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
				"adult" => adult = value,
				"op" => {
					if value == "1" {
						qs.push(
							&format!("vars[tax_query][{tax_query_idx}][operation]"),
							Some("AND"),
						);
					}
				}
				_ => continue,
			},
			FilterValue::MultiSelect { id, included, .. } => match id.as_str() {
				"genre[]" => {
					qs.push(
						&format!("vars[tax_query][{tax_query_idx}][taxonomy]"),
						Some("wp-manga-genre"),
					);
					qs.push(
						&format!("vars[tax_query][{tax_query_idx}][field]"),
						Some("slug"),
					);
					for (idx, id) in included.iter().enumerate() {
						qs.push(
							&format!("vars[tax_query][{tax_query_idx}][terms][{idx}]"),
							Some(id),
						);
					}
					tax_query_idx += 1;
				}
				"status[]" => {
					qs.push(
						&format!("vars[meta_query][{meta_query_idx}][key]"),
						Some("_wp_manga_status"),
					);
					for (idx, id) in included.iter().enumerate() {
						qs.push(
							&format!("vars[meta_query][{meta_query_idx}][value][{idx}]"),
							Some(id),
						);
					}
					meta_query_idx += 1;
				}
				_ => continue,
			},
			_ => {}
		}
	}
	if !adult.is_empty() && adult != "all" {
		qs.push(
			&format!("vars[meta_query][{meta_query_idx}][key]"),
			Some("manga_adult_content"),
		);
		qs.push(
			&format!("vars[meta_query][{meta_query_idx}][compare]"),
			Some(if adult == "0" { "not exists" } else { "exists" }),
		);
	}
	let url = format!("{}/wp-admin/admin-ajax.php", params.base_url);
	Ok(Request::post(url)?
		.body(qs.to_string())
		.header("X-Requested-With", "XMLHttpRequest")
		.header("Content-Type", "application/x-www-form-urlencoded"))
}

pub fn response(request: Request) -> Result<Response> {
	checked(request.send()?)
}

// The ajax navigation stays on the last page, so a page stating its result count decides
pub fn has_next_page(params: &Params, html: &Document, page: i32) -> bool {
	let total = html
		.select_first(".c-blog__heading .h4")
		.and_then(|heading| heading.text())
		.filter(|heading| heading.contains("result"))
		.and_then(|heading| {
			let count = heading.trim_start_matches(|c: char| !c.is_ascii_digit());
			let end = count
				.find(|c: char| !c.is_ascii_digit() && c != ',')
				.unwrap_or(count.len());
			count[..end].replace(',', "").parse::<i32>().ok()
		});
	let per_page = html.select("script").and_then(|scripts| {
		scripts
			.filter_map(|script| script.data().or_else(|| script.html()))
			.find_map(|data| {
				let (_, value) = data.split_once("\"posts_per_page\":")?;
				let end = value
					.find(|c: char| !c.is_ascii_digit())
					.unwrap_or(value.len());
				value[..end].parse::<i32>().ok().filter(|&n| n > 0)
			})
	});
	match total.zip(per_page) {
		Some((total, per_page)) => page * per_page < total,
		None => html.select_first(&params.next_page_selector).is_some(),
	}
}

pub fn checked(response: Response) -> Result<Response> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("HTTP {status}");
	}
	Ok(response)
}

pub fn get_html(request: Request) -> Result<Document> {
	Ok(response(request)?.get_html()?)
}

// The chapter lock plugin marks nothing in the chapter list; the series page asks it instead.
pub fn plugin_locked_slugs(params: &Params, html: &Document) -> Vec<String> {
	let Some(manga_id) = html
		.select_first("script#mhcl-frontend-js-extra")
		.and_then(|script| script.html())
		.and_then(|data| {
			let json = data.get(data.find('{')?..=data.rfind('}')?)?;
			serde_json::from_str::<LockScript>(json).ok()
		})
		.map(|script| script.manga_id)
	else {
		return Vec::new();
	};
	Request::post(format!("{}/wp-admin/admin-ajax.php", params.base_url))
		.ok()
		.map(|request| {
			request
				.body(format!("action=mhcl_frontend_status&manga_id={manga_id}"))
				.header("Content-Type", "application/x-www-form-urlencoded")
		})
		.and_then(|request| request.json_owned::<LockStatus>().ok())
		.map(|status| {
			let LockData {
				locked,
				unlocked,
				mut url_map,
			} = status.data;
			locked
				.into_iter()
				.filter(|id| !unlocked.contains(id))
				.filter_map(|id| url_map.remove(&id.to_string()))
				.map(|url| chapter_slug(&url))
				.collect()
		})
		.unwrap_or_default()
}

// The lock plugin matches chapters by the last path segment, ignoring case, query and fragment.
pub fn chapter_slug(url: &str) -> String {
	url.split(['?', '#'])
		.next()
		.unwrap_or_default()
		.trim_end_matches('/')
		.rsplit('/')
		.next()
		.unwrap_or_default()
		.to_lowercase()
}

// A new chapter's date is only the `c-new-tag` title ("1 day ago"); older ones are text.
pub fn element_date(params: &Params, element: &Element) -> Option<i64> {
	let date = element
		.select_first(".c-new-tag")
		.and_then(|tag| tag.attr("title"))
		.map(|title| title.trim().into())
		.or_else(|| element.text())
		.filter(|date: &String| !date.is_empty())?;
	Some(parse_chapter_date(params, &date))
}

// "Chapter 12" repeats the number and "Chapter 12 - Name" carries a name; "Re-Birth" is a name.
pub fn chapter_title(text: String, number: Option<f32>) -> Option<String> {
	let label = text
		.strip_prefix("Chapter ")
		.or_else(|| text.strip_prefix("Ch."))
		.unwrap_or(&text)
		.trim();
	let numbered = |value: &str| number.is_some_and(|number| value.parse::<f32>() == Ok(number));
	if text.is_empty() || numbered(label) {
		return None;
	}
	if let Some((prefix, title)) = label.split_once(" - ")
		&& numbered(prefix.trim())
	{
		return (!title.trim().is_empty()).then(|| title.trim().into());
	}
	Some(text)
}

// Cards carry no type; custom badges such as "Novel (Completed)" are all that names one.
pub fn has_novel_badge(card: &Element) -> bool {
	card.select(".manga-title-badges")
		.into_iter()
		.flatten()
		.filter_map(|badge| badge.text())
		.any(|badge| badge.to_ascii_lowercase().starts_with("novel"))
}

// Details keep the card's labelled title when the page has no title element.
pub fn novel_label(title: String, is_novel: bool) -> String {
	if is_novel && !title.ends_with(" (Novel)") {
		format!("{title} (Novel)")
	} else {
		title
	}
}

pub fn chapter_locked(params: &Params, row: &Element) -> bool {
	row.has_class("premium") || row.select_first(&params.chapter_locked_selector).is_some()
}

pub fn credits(html: &Document, selector: &str) -> Option<Vec<String>> {
	let mut names: Vec<String> = Vec::new();
	for text in html.select(selector)?.filter_map(|el| el.text()) {
		// Some sites keep every credit in one term ("Pome Plums, Hwa Yeon Jae, Monopoly").
		for name in text.split(',').map(str::trim) {
			// Placeholders for a credit not yet known.
			let placeholder =
				name.eq_ignore_ascii_case("tba") || name.eq_ignore_ascii_case("updating");
			if !name.is_empty() && !placeholder && !names.iter().any(|known| known == name) {
				names.push(name.into());
			}
		}
	}
	(!names.is_empty()).then_some(names)
}

// Headings ("Synopsis", "PV") and video embeds sit beside the synopsis paragraphs.
pub fn description(container: &Element, paragraph: &str) -> Option<String> {
	let text = if container.select_first("p").is_none() {
		crate::markdown::text(container)
	} else {
		container
			.select(paragraph)
			.into_iter()
			.flatten()
			.map(|p| crate::markdown::text(&p))
			.filter(|text| !text.is_empty())
			.collect::<Vec<_>>()
			.join("\n\n")
	};
	(!text.is_empty()).then_some(text)
}

pub fn adult_shown(card: &Element) -> bool {
	let adult = card.select_first(".manga-title-badges.adult").is_some();
	match crate::settings::adult_content().as_str() {
		"0" => !adult,
		"1" => adult,
		_ => true,
	}
}

// parses chapter date string (either relative or with the configured format)
pub fn parse_chapter_date(params: &Params, date: &str) -> i64 {
	let result = parse_date_with_options(
		date,
		&params.datetime_format,
		&params.datetime_locale,
		&params.datetime_timezone,
	);
	if let Some(result) = result {
		return result;
	}

	let now = current_date();

	if date.contains("today") {
		return now;
	}

	if date.contains("yesterday") || date.contains("يوم واحد") {
		return now - 60 * 60 * 24;
	}

	if date.contains("يوم وايومين") {
		return now - 2 * 60 * 60 * 24; // day before yesterday
	}

	// fall back to parsing relative date
	// returns current date if not a relative date / it fails to parse
	parse_relative_date(date, now)
}

// parses a relative date string (e.g. "21 horas ago")
pub fn parse_relative_date(date: &str, current_date: i64) -> i64 {
	// extract the first number found in the string
	let number = date
		.split_whitespace()
		.find_map(|word| word.parse::<i64>().ok())
		.unwrap_or(0);

	let date_lc = date.to_lowercase();

	// check if any word in a set is present in the string
	fn any_word_in(haystack: &str, words: &[&str]) -> bool {
		words.iter().any(|&w| haystack.contains(w))
	}

	const SECOND: i64 = 1;
	const MINUTE: i64 = 60 * SECOND;
	const HOUR: i64 = 60 * MINUTE;
	const DAY: i64 = 24 * HOUR;
	const WEEK: i64 = 7 * DAY;
	const MONTH: i64 = 30 * DAY;
	const YEAR: i64 = 365 * DAY;

	let offset = if any_word_in(
		&date_lc,
		&[
			"hari",
			"gün",
			"jour",
			"día",
			"dia",
			"day",
			"วัน",
			"ngày",
			"giorni",
			"أيام",
			"天",
		],
	) {
		number * DAY
	} else if any_word_in(
		&date_lc,
		&[
			"jam",
			"saat",
			"heure",
			"hora",
			"hour",
			"ชั่วโมง",
			"giờ",
			"ore",
			"ساعة",
			"小时",
		],
	) {
		number * HOUR
	} else if any_word_in(
		&date_lc,
		&["menit", "dakika", "min", "minute", "minuto", "นาที", "دقائق"],
	) {
		number * MINUTE
	} else if any_word_in(&date_lc, &["detik", "segundo", "second", "วินาที"]) {
		number * SECOND
	} else if any_word_in(&date_lc, &["week", "semana"]) {
		number * WEEK
	} else if any_word_in(&date_lc, &["month", "mes"]) {
		number * MONTH
	} else if any_word_in(&date_lc, &["year", "año"]) {
		number * YEAR
	} else {
		0
	};

	current_date - offset
}

// decodes a hex string into a byte array
pub fn decode_hex(s: &str) -> Option<Vec<u8>> {
	if !s.len().is_multiple_of(2) {
		return None;
	}

	let mut bytes = Vec::with_capacity(s.len() / 2);

	let chars: Vec<_> = s.chars().collect();
	for i in (0..s.len()).step_by(2) {
		let hi = chars[i].to_digit(16)? as u8;
		let lo = chars[i + 1].to_digit(16)? as u8;
		bytes.push((hi << 4) | lo);
	}

	Some(bytes)
}

#[cfg(test)]
mod test {
	use super::*;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn test_decode_hex() {
		use aidoku::alloc::vec;
		assert_eq!(
			decode_hex("642c5182b3040fe8"),
			Some(vec![100, 44, 81, 130, 179, 4, 15, 232])
		);
	}
}
