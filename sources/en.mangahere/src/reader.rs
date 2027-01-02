use aidoku::{
	Page, PageContent, PageContext, Result,
	alloc::{String, Vec, format},
	prelude::*,
};

use crate::helpers::{absolute_url, request};

pub fn page(url: &str) -> Page {
	Page {
		content: PageContent::url(absolute_url(url)),
		..Default::default()
	}
}

// Reverses the packer's base-radix codes, whose digits run 0-9, a-z, then A-Z.
fn decode_word(word: &str, radix: usize) -> Option<usize> {
	// It never writes a leading zero, so "001" in a file path is not a code.
	if word.len() > 1 && word.starts_with('0') {
		return None;
	}
	word.bytes().try_fold(0usize, |index, byte| {
		let digit = match byte {
			b'0'..=b'9' => byte - b'0',
			b'a'..=b'z' => byte - b'a' + 10,
			b'A'..=b'Z' => byte - b'A' + 36,
			_ => return None,
		} as usize;
		(digit < radix).then_some(())?;
		index.checked_mul(radix)?.checked_add(digit)
	})
}

// Undoes `eval(function(p,a,c,k,e,d){..}('payload',radix,count,'word|word'.split('|')))`, which
// swaps every word of a script for its index in the list.
pub fn unpack(script: &str) -> Option<String> {
	let (_, body) = script.split_once("}('")?;
	let mut payload = String::new();
	let mut chars = body.char_indices();
	let end = loop {
		match chars.next()? {
			(_, '\\') => payload.push(chars.next()?.1),
			(index, '\'') => break index,
			(_, other) => payload.push(other),
		}
	};
	let mut arguments = body[end + 1..].splitn(4, ',').skip(1);
	let radix = arguments.next()?.parse().ok()?;
	let (words, _) = arguments
		.nth(1)?
		.strip_prefix('\'')?
		.split_once("'.split(")?;
	let words: Vec<&str> = words.split('|').collect();

	let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
	let mut output = String::new();
	let mut rest = payload.as_str();
	while !rest.is_empty() {
		let (word, after) = rest.split_at(rest.find(|c| !is_word(c)).unwrap_or(rest.len()));
		output.push_str(
			decode_word(word, radix)
				.and_then(|index| words.get(index))
				.filter(|known| !word.is_empty() && !known.is_empty())
				.unwrap_or(&word),
		);
		let (gap, after) = after.split_at(after.find(is_word).unwrap_or(after.len()));
		output.push_str(gap);
		rest = after;
	}
	Some(output)
}

// Webtoon chapters carry their whole image list in a packed `newImgs` array.
pub fn image_list(html: &str) -> Option<Vec<Page>> {
	let script = html
		.split("eval(")
		.skip(1)
		.filter_map(unpack)
		.find(|script| script.contains("newImgs=["))?;
	let (_, list) = script.split_once("newImgs=[")?;
	let (list, _) = list.split_once(']')?;
	let pages: Vec<_> = list
		.split('\'')
		.filter(|url| url.starts_with("//"))
		.map(page)
		.collect();
	(!pages.is_empty()).then_some(pages)
}

pub fn script_number(html: &str, name: &str) -> Option<i32> {
	let (_, value) = html.split_once(&format!("var {name}"))?;
	value
		.trim_start_matches([' ', '='])
		.split(|c: char| !c.is_ascii_digit())
		.next()?
		.parse()
		.ok()
}

pub fn image_url(script: &str) -> Option<String> {
	let script = unpack(script)?;
	let (_, base) = script.split_once("pix=\"")?;
	let (_, path) = script.split_once("pvalue=[\"")?;
	Some(absolute_url(&format!(
		"{}{}",
		base.split('"').next()?,
		path.split('"').next()?
	)))
}

pub fn fetch_image_url(url: &str, chapter_url: &str) -> Result<String> {
	let script = request(url)?
		.header("Referer", chapter_url)
		.header("X-Requested-With", "XMLHttpRequest")
		.string()?;
	let image = image_url(&script).ok_or_else(|| error!("Page image not found"))?;
	// Chapters the site withholds answer with this picture for every page.
	if image.ends_with("/images/war.jpg") {
		bail!("MangaHere doesn't offer the pages of this chapter");
	}
	Ok(image)
}

pub fn desktop_pages(chapter_url: &str) -> Result<Vec<Page>> {
	let html = request(&format!("{chapter_url}1.html"))?.string()?;
	if let Some(pages) = image_list(&html) {
		return Ok(pages);
	}
	let id = script_number(&html, "chapterid");
	let count = script_number(&html, "imagecount");
	let (Some(id), Some(count)) = (id, count) else {
		bail!("Chapter has no readable pages");
	};
	let page_url =
		|number: i32| format!("{chapter_url}chapterfun.ashx?cid={id}&page={number}&key=");
	fetch_image_url(&page_url(1), chapter_url)?;
	// Each page's image address takes its own request, made when the page is opened.
	Ok((1..=count)
		.map(|number| {
			let mut context = PageContext::new();
			context.insert("chapter".into(), chapter_url.into());
			Page {
				content: PageContent::url_context(page_url(number), context),
				..Default::default()
			}
		})
		.collect())
}
