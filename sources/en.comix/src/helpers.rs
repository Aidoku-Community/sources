use crate::{
	VERIFY_COOKIE_KEY,
	models::{ChapterDetailsResponse, ChapterResponse, ComixChapter},
	settings::get_verify_cookie,
	web::ComixWebView,
};
use aidoku::{
	Chapter, HashMap, Page, PageContent, Result,
	alloc::{
		Vec, format,
		string::{String, ToString},
	},
	imports::net::Request,
	imports::std::current_date,
};

pub fn create_request_get(url: &str) -> Result<Request> {
	let mut request = Request::get(url)?;
	if let Some(token) = get_verify_cookie() {
		request = request.header("Cookie", &format!("{VERIFY_COOKIE_KEY}={token}"));
	}
	Ok(request)
}

fn is_official_like(ch: &ComixChapter) -> bool {
	ch.group.as_ref().is_some_and(|g| g.id == 10702) || ch.is_official
}

/// Scanlator shown for a chapter version; also the group remembered per manga.
pub fn group_label(ch: &ComixChapter) -> Option<&str> {
	match &ch.group {
		Some(group) => Some(&group.name),
		None if ch.is_official => Some("Official"),
		None => None,
	}
}

pub fn is_better(new_ch: &ComixChapter, cur: &ComixChapter) -> bool {
	let official_new = is_official_like(new_ch);
	let official_cur = is_official_like(cur);

	if official_new && !official_cur {
		return true;
	}
	if !official_new && official_cur {
		return false;
	}

	if new_ch.votes > cur.votes {
		return true;
	}
	if new_ch.votes < cur.votes {
		return false;
	}

	let new_created_at = new_ch.created_at();
	let cur_created_at = cur.created_at();
	new_created_at > cur_created_at
}

pub fn dedup_insert(map: &mut HashMap<String, ComixChapter>, ch: ComixChapter) {
	let key = ch.number.to_string();
	match map.get(&key) {
		None => {
			map.insert(key, ch);
		}
		Some(current) => {
			if is_better(&ch, current) {
				map.insert(key, ch);
			}
		}
	}
}

// parse strings like "3d", "2w", "1mo", "5mos", "1yr"
pub fn parse_relative_date_string(string: &str) -> i64 {
	let now = current_date();

	let s = string.trim();
	let mut num = String::new();
	let mut unit = String::new();

	for c in s.chars() {
		if c.is_whitespace() && !unit.is_empty() {
			break;
		}
		if c.is_ascii_digit() {
			num.push(c);
		} else {
			unit.push(c);
		}
	}

	let n: i64 = num.parse().unwrap_or(0);

	let seconds = match unit.to_lowercase().as_str() {
		"s" | "sec" | "secs" | "second" | "seconds" => n,
		"m" | "min" | "mins" | "minute" | "minutes" => n * 60,
		"h" | "hr" | "hrs" | "hour" | "hours" => n * 3600,
		"d" | "day" | "days" => n * 86400,
		"w" | "wk" | "wks" | "week" | "weeks" => n * 7 * 86400,
		"mo" | "mos" | "month" | "months" => n * 30 * 86400,
		"y" | "yr" | "yrs" | "year" | "years" => n * 365 * 86400,
		_ => 0,
	};

	now - seconds
}

/// Number of a chapter version. Looked up by its key in the chapter list when the app
/// only passes the manga and chapter keys.
pub fn chapter_number(
	web_view: &mut ComixWebView,
	api_url: &str,
	manga_key: &str,
	chapter: &Chapter,
) -> Result<Option<f32>> {
	if chapter.chapter_number.is_some() {
		return Ok(chapter.chapter_number);
	}
	let mut page = 1;
	loop {
		let url = format!(
			"{api_url}/manga/{manga_key}/chapters?limit=100&page={page}&order[number]=desc"
		);
		let response = web_view.build_request(&url)?.send()?;
		let result = web_view
			.decode_json_owned::<ChapterDetailsResponse>(&response)?
			.result;
		if let Some(found) = result
			.items
			.iter()
			.find(|c| c.id.to_string() == chapter.key)
		{
			return Ok(Some(found.number));
		}
		if result.meta.page >= result.meta.last_page {
			return Ok(None);
		}
		page += 1;
	}
}

/// Pages of one chapter version; `None` when this version is broken.
pub fn fetch_pages(
	web_view: &mut ComixWebView,
	api_url: &str,
	id: &str,
) -> Result<Option<Vec<Page>>> {
	let response = web_view
		.build_request(&format!("{api_url}/chapters/{id}"))?
		.send()?;
	// only a missing or empty chapter counts as broken; challenges, rate limits and
	// decoding errors hit every version alike, so report them instead
	if response.status_code() == 404 {
		return Ok(None);
	}
	let Some(result) = web_view
		.decode_json_owned::<ChapterResponse>(&response)?
		.result
	else {
		return Ok(None);
	};

	let base_url = result.pages.base_url.trim_end_matches('/');
	let pages: Vec<Page> = result
		.pages
		.items
		.into_iter()
		.map(|page| {
			let url = if page.url.starts_with("http") {
				page.url
			} else {
				format!("{base_url}/{}", page.url.trim_start_matches('/'))
			};
			Page {
				content: PageContent::url(url),
				..Default::default()
			}
		})
		.collect();
	Ok((!pages.is_empty()).then_some(pages))
}
