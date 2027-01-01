use crate::{REFERER, SESSION_KEY, models::*, parsing, request_policy};
use aidoku::{
	Result,
	alloc::{String, Vec, string::ToString},
	imports::{
		defaults::{DefaultValue, defaults_get, defaults_get_map, defaults_set},
		html::Document,
		js::WebView,
		net::Request,
		std::{current_date, sleep},
	},
	prelude::*,
};

fn remember_session(view: &WebView) -> Result<()> {
	let session = BrowserSession {
		user_agent: view.eval("navigator.userAgent")?,
		cookies: view
			.get_cookies()?
			.into_iter()
			.filter(|cookie| {
				matches!(
					cookie.domain.trim_start_matches('.'),
					"zipcomic.com" | "www.zipcomic.com"
				)
			})
			.map(|cookie| BrowserCookie {
				name: cookie.name,
				value: cookie.value,
				domain: cookie.domain,
				path: cookie.path,
				expires: cookie.expires_date,
				secure: cookie.is_secure,
			})
			.collect(),
	};
	defaults_set(
		SESSION_KEY,
		DefaultValue::String(serde_json::to_string(&session)?),
	);
	Ok(())
}

pub fn session_request(url: &str) -> Result<Request> {
	let session = defaults_get::<String>(SESSION_KEY)
		.and_then(|value| serde_json::from_str::<BrowserSession>(&value).ok())
		.unwrap_or_default();
	let mut request = Request::get(url)?.header("Referer", REFERER);
	if !session.user_agent.is_empty() {
		request = request.header("User-Agent", &session.user_agent);
	}
	let cookie = request_policy::cookie_header(
		url,
		session.cookies.iter().map(BrowserCookie::as_ref),
		current_date(),
	)
	.or_else(|| {
		let cookies = defaults_get_map("verify")?;
		let value = cookies.get("cf_clearance")?;
		request_policy::cookie_header(
			url,
			[request_policy::CookieRef {
				name: "cf_clearance",
				value,
				domain: ".zipcomic.com",
				path: "/",
				expires: None,
				secure: true,
			}],
			current_date(),
		)
	});
	if let Some(cookie) = cookie {
		request = request.header("Cookie", &cookie);
	}
	Ok(request)
}

// Series and issue data are present in the server HTML (as in Paperback).
// Avoid navigating a full reader and downloading all its images a first time.
fn native_snapshot(url: &str, kind: &Kind) -> Option<Snapshot> {
	if matches!(kind, Kind::List) || defaults_get::<String>(SESSION_KEY).is_none() {
		return None;
	}
	let html: Document = session_request(url).ok()?.timeout(10.0).html().ok()?;
	html.select_first("#main-container")?;
	let mut data = Snapshot {
		state: "ready".into(),
		..Default::default()
	};
	match kind {
		Kind::Reader => {
			data.images = html
				.select("#images img")?
				.map(|image| {
					let url = image.attr("abs:src")?;
					parsing::valid_image_url(&url).then_some(url)
				})
				.collect::<Option<Vec<_>>>()?;
			if data.images.is_empty() {
				return None;
			}
			data.has_reader = true;
		}
		Kind::Series { details, chapters } => {
			data.title = html
				.select_first("h1")
				.and_then(|element| element.text())
				.unwrap_or_default();
			data.cover = html
				.select_first("img[src*='cover']")
				.and_then(|element| element.attr("abs:src"));
			for label in html.select("strong.text-success")? {
				let label_text = label.text()?;
				let name = label_text.trim_end_matches(':').trim().to_lowercase();
				let parent = label.parent()?;
				let text = parent.text().unwrap_or_default();
				let value = text
					.strip_prefix(&label_text)
					.unwrap_or(&text)
					.trim()
					.to_string();
				let links = parent
					.select("a")
					.map(|links| {
						links
							.filter_map(|link| link.text())
							.filter(|text| !text.is_empty())
							.collect()
					})
					.unwrap_or_default();
				data.info.insert(name, Info { text: value, links });
			}
			let description = html
				.select("h1 ~ div.push-10-t:not(:has(strong.text-success))")?
				.filter_map(|element| element.text())
				.filter(|text| !text.is_empty())
				.collect::<Vec<_>>()
				.join("\n\n");
			data.description = (!description.is_empty()).then_some(description);
			data.has_details = !data.title.is_empty() && !data.info.is_empty();
			data.has_chapters = html.select_first("table").is_some();
			if (*details && !data.has_details) || (*chapters && !data.has_chapters) {
				return None;
			}
			if *chapters {
				for row in html.select("table tr")? {
					let Some(link) = row.select_first("a[href*='-issue-']") else {
						continue;
					};
					let href = link.attr("abs:href")?;
					let key = href
						.strip_prefix(REFERER)?
						.trim_end_matches('/')
						.to_string();
					if parsing::item_url(&key).is_none()
						|| data.chapters.iter().any(|issue| issue.key == key)
					{
						continue;
					}
					let title = link.text().unwrap_or_default();
					data.chapters.push(Issue {
						key,
						number: parsing::issue_number(&title),
						title,
					});
				}
			}
		}
		Kind::List => return None,
	}
	Some(data)
}

pub fn load(url: &str, kind: Kind) -> Result<Snapshot> {
	if let Some(snapshot) = native_snapshot(url, &kind) {
		return Ok(snapshot);
	}
	let view = WebView::new();
	view.load(Request::get(url)?.header("Referer", REFERER).timeout(20.0))?;
	let mut verification = false;
	for _ in 0..25 {
		if let Ok(json) = view.eval(include_str!("snapshot.js"))
			&& let Ok(snapshot) = serde_json::from_str::<Snapshot>(&json)
		{
			verification = snapshot.state == "verification";
			if snapshot.state == "missing" {
				bail!("ZipComic content was not found.");
			}
			let ready = match kind {
				Kind::List => true,
				Kind::Series { details, chapters } => {
					(!details || snapshot.has_details) && (!chapters || snapshot.has_chapters)
				}
				Kind::Reader => snapshot.has_reader && !snapshot.images.is_empty(),
			};
			if snapshot.state == "ready" && ready {
				remember_session(&view)?;
				return Ok(snapshot);
			}
		}
		sleep(1);
	}
	if verification {
		bail!("Open Verify ZipComic Access in source settings, wait for the homepage, then retry.");
	}
	bail!("ZipComic did not finish loading. Verify access in source settings and retry.")
}

// Genre pages use the same server-rendered cards as the homepage/search.
// Parse only content after checking the normal site layout, never challenge HTML.
pub fn native_list(html: Document, page: i32) -> Option<Snapshot> {
	html.select_first("#main-container")?;
	let mut data = Snapshot {
		state: "ready".into(),
		..Default::default()
	};
	for image in html.select("img.img-responsive")? {
		let src = image.attr("abs:src")?;
		if !src.contains("/img/") {
			continue;
		}
		let Some(key) = image
			.parent()
			.and_then(|a| a.attr("abs:href"))
			.and_then(|url| parsing::series_key(&url).map(ToString::to_string))
		else {
			continue;
		};
		if data.cards.iter().any(|card| card.key == key) {
			continue;
		}
		let title = image
			.attr("alt")
			.filter(|v| !v.trim().is_empty())
			.unwrap_or_else(|| key.clone());
		data.cards.push(Card {
			key,
			title,
			cover: Some(src),
		});
	}
	let next = format!("p={}", page.max(1) + 1);
	data.next = html.select(".pagination a")?.any(|a| {
		a.attr("href")
			.is_some_and(|href| href.split(['?', '&', '#']).any(|part| part == next))
	});
	Some(data)
}
