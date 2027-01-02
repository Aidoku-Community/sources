use crate::{
	BASE_URL, Mvlempyr,
	helpers::{posts_request, status},
	models::Post,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, MangaWithChapter,
	Result,
	alloc::{Vec, vec},
	imports::{
		html::{Document, Element},
		net::Request,
	},
	prelude::*,
};

fn card(element: &Element) -> Option<Manga> {
	// Every row's cover names the novel, unlike its links
	let image = element.select_first("img")?;
	Some(Manga {
		key: element
			.select_first("a[href^='/novel/']")?
			.attr("href")?
			.strip_prefix("/novel/")?
			.into(),
		title: image.attr("alt").filter(|title| !title.is_empty())?,
		cover: image.attr("src"),
		..Default::default()
	})
}

fn slide(element: &Element) -> Option<Manga> {
	let text = |selector: &str| element.select_first(selector)?.text();
	let mut tags: Vec<_> = element
		.select("a[href^='/genre/']")?
		.filter_map(|genre| genre.text())
		.collect();
	tags.sort_unstable();
	if let Some(rating) = text(".mini-rating-text") {
		tags.insert(0, format!("★ {rating}"));
	}
	Some(Manga {
		description: text(".novelsynopsis"),
		status: status(&text(".novelstatustextmedium").unwrap_or_default()),
		tags: Some(tags),
		..card(element)?
	})
}

// Uploads come in runs of one novel's chapters, newest first.
pub fn updates(posts: Vec<Post>) -> Vec<MangaWithChapter> {
	let mut codes = Vec::new();
	let mut updates = Vec::new();
	for post in posts {
		if !codes.contains(&post.acf.novel_code) {
			codes.push(post.acf.novel_code);
			updates.push(post.into());
		}
	}
	updates
}

pub fn layout(html: &Document, posts: Vec<Post>) -> HomeLayout {
	let scroller = |title: &'static str, class: &str, listing: Option<&str>| {
		let entries: Vec<Link> = html
			.select(format!(".{class}-section [role=listitem]"))
			.into_iter()
			.flatten()
			.filter_map(|item| Some(card(&item)?.into()))
			.collect();
		(
			title,
			entries.is_empty(),
			HomeComponentValue::Scroller {
				entries,
				listing: listing.map(|id| Listing {
					id: id.into(),
					name: title.into(),
					..Default::default()
				}),
			},
		)
	};
	let featured: Vec<Manga> = html
		.select(".random-find-section .slide_item")
		.into_iter()
		.flatten()
		.take(10)
		.filter_map(|item| slide(&item))
		.collect();
	let updates = updates(posts);
	let components = vec![
		(
			"Random Find",
			featured.is_empty(),
			HomeComponentValue::BigScroller {
				entries: featured,
				auto_scroll_interval: Some(6.0),
			},
		),
		scroller("Popular", "popular", None),
		scroller("Trending", "trending", None),
		scroller("Recommended", "recommended", None),
		(
			"New Updates",
			updates.is_empty(),
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: updates,
				listing: Some(Listing {
					id: "latest".into(),
					name: "New Updates".into(),
					..Default::default()
				}),
			},
		),
		scroller("New Arrivals", "new-arrivals", Some("new_arrivals")),
		scroller("Completed", "completed", Some("completed")),
		scroller("Romance", "romance", Some("romance")),
	];
	HomeLayout {
		components: components
			.into_iter()
			.filter(|(_, is_empty, _)| !is_empty)
			.map(|(title, _, value)| HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value,
			})
			.collect(),
	}
}

impl Home for Mvlempyr {
	fn get_home(&self) -> Result<HomeLayout> {
		let mut responses =
			Request::send_all([Request::get(BASE_URL)?, posts_request("", 1)?]).into_iter();
		let html = responses
			.next()
			.ok_or(error!("MVLEMPYR sent no home page"))??
			.get_html()?;
		let posts = responses
			.next()
			.and_then(|posts| posts.ok()?.get_json_owned().ok())
			.unwrap_or_default();
		Ok(layout(&html, posts))
	}
}
