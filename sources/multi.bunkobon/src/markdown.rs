use aidoku::{
	alloc::{String, Vec},
	imports::html::{Element, Kind},
};
use core::mem::take;

// The classes a book's stylesheet makes bold or italic
#[derive(Default)]
pub struct Styles {
	bold: Vec<String>,
	italic: Vec<String>,
}

impl Styles {
	pub fn add(&mut self, css: &str) {
		for rule in css.split('}') {
			let Some((selectors, body)) = rule.rsplit_once('{') else {
				continue;
			};
			let (bold, italic) = css_emphasis(body);
			let classes = || {
				selectors.split(',').filter_map(|selector| {
					let (_, class) = selector.split_whitespace().last()?.split_once('.')?;
					Some(String::from(class))
				})
			};
			if bold {
				self.bold.extend(classes());
			}
			if italic {
				self.italic.extend(classes());
			}
		}
	}
}

// Whether the style is bold, and whether it is italic
fn css_emphasis(style: &str) -> (bool, bool) {
	let has = |name: &str, values: &[&str]| {
		style.split(';').any(|declaration| {
			declaration
				.split_once(':')
				.is_some_and(|(property, value)| {
					property.trim() == name
						&& values.iter().any(|start| value.trim().starts_with(start))
				})
		})
	};
	(
		has("font-weight", &["bold", "6", "7", "8", "9"]),
		has("font-style", &["italic", "oblique"]),
	)
}

// The app crashes on a paragraph of hundreds of nodes, so each line is one and few are escaped
struct Markdown<'a> {
	styles: &'a Styles,
	paragraphs: Vec<String>,
	line: String,
	// Markers a line writes before its first character
	open: Vec<&'static str>,
	// Where this line's markers begin
	written: Vec<usize>,
	// Reopening continues this one, since "**A****B**" isn't bold
	just_closed: Option<(&'static str, usize)>,
}

impl Markdown<'_> {
	// "**Note:**Text" isn't bold, so the punctuation goes outside when a letter follows
	fn trim_emphasis(&mut self, marker: &str, start: usize) {
		let end = self.line.len() - marker.len();
		let inner = self.line[..end]
			.trim_end_matches(|c: char| !c.is_alphanumeric())
			.len();
		if inner == end {
			return;
		}
		self.line.truncate(end);
		if inner > start {
			self.line.insert_str(inner, marker);
		} else {
			self.line.replace_range(start..start + marker.len(), "");
		}
	}

	fn text(&mut self, text: &str) {
		for c in text.chars() {
			// "** word**" isn't bold, and books wrap their lines mid-sentence
			if c.is_whitespace() {
				if !self.line.is_empty() && !self.line.ends_with(' ') {
					self.line.push(' ');
					self.just_closed = None;
				}
				continue;
			}
			while let Some(&marker) = self.open.get(self.written.len()) {
				match self.just_closed.take() {
					Some((closed, start)) if closed == marker => {
						self.line.truncate(self.line.len() - marker.len());
						self.written.push(start);
					}
					_ => {
						self.written.push(self.line.len());
						self.line.push_str(marker);
					}
				}
			}
			if let Some((marker, start)) = self.just_closed.take()
				&& c.is_alphanumeric()
			{
				self.trim_emphasis(marker, start);
			}
			// "-", "#" or "1." would begin a list or heading
			let block = (self.line.is_empty() && matches!(c, '#' | '-' | '+' | '='))
				|| (matches!(c, '.' | ')')
					&& !self.line.is_empty()
					&& self.line.bytes().all(|b| b.is_ascii_digit()));
			if block
				|| matches!(
					c,
					'\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '~' | '|'
				) {
				self.line.push('\\');
			}
			self.line.push(c);
		}
	}

	fn emphasis(&mut self, marker: &'static str, content: impl FnOnce(&mut Self)) {
		// Nesting the same emphasis would print its markers
		if self.open.contains(&marker) {
			content(self);
			return;
		}
		self.open.push(marker);
		content(self);
		if self.written.len() == self.open.len()
			&& let Some(start) = self.written.pop()
		{
			let trailing = self.line.split_off(self.line.trim_end().len());
			self.line.push_str(marker);
			self.line.push_str(&trailing);
			self.just_closed = trailing.is_empty().then_some((marker, start));
		}
		self.open.pop();
	}

	fn end_line(&mut self) {
		self.line.truncate(self.line.trim_end().len());
		for marker in self.open[..self.written.len()].iter().rev() {
			self.line.push_str(marker);
		}
		self.written.clear();
		self.just_closed = None;
		if !self.line.is_empty() {
			self.paragraphs.push(take(&mut self.line));
		}
	}

	// Only child_nodes has the text, and only children have tag names in the test runner
	fn element(&mut self, element: &Element) {
		let mut children = element.children();
		for node in element.child_nodes() {
			match node.kind() {
				Kind::TextNode => self.text(&node.text().unwrap_or_default()),
				Kind::Element => {
					if let Some(child) = children.next() {
						self.child(&child);
					}
				}
				_ => {}
			}
		}
	}

	fn child(&mut self, child: &Element) {
		let tag = child.tag_name().unwrap_or_default();
		match tag.as_str() {
			"br" => self.end_line(),
			"hr" => {
				self.end_line();
				self.paragraphs.push("---".into());
			}
			"h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
				self.end_line();
				let hashes = &"######"[..usize::from(tag.as_bytes()[1] - b'0')];
				self.line.push_str(hashes);
				self.line.push(' ');
				self.styled(&tag, child);
				if self.line.trim_end() == hashes {
					self.line.clear();
				}
				self.end_line();
			}
			"p" | "div" | "section" | "blockquote" | "li" | "tr" => {
				self.end_line();
				self.styled(&tag, child);
				self.end_line();
			}
			"svg" | "style" | "script" | "rp" => {}
			// A reading above a word, left out when it only says how to pronounce it
			"rt" => {
				let reading = child.text().unwrap_or_default();
				if reading
					.chars()
					.any(|c| !matches!(c, '\u{3041}'..='\u{309f}' | 'ー' | ' ' | '\u{3000}'))
				{
					self.text("(");
					self.element(child);
					self.text(")");
				}
			}
			_ => self.styled(&tag, child),
		}
	}

	// Most bold and italic text is styled, not tagged
	fn styled(&mut self, tag: &str, element: &Element) {
		let (mut bold, mut italic) = css_emphasis(&element.attr("style").unwrap_or_default());
		for class in element.attr("class").unwrap_or_default().split_whitespace() {
			bold |= self.styles.bold.iter().any(|name| name == class);
			italic |= self.styles.italic.iter().any(|name| name == class);
		}
		// Headings are bold already
		bold = matches!(tag, "strong" | "b") || (bold && !tag.starts_with('h'));
		italic |= matches!(tag, "em" | "i");
		match (bold, italic) {
			(true, true) => self.emphasis("**", |m| m.emphasis("*", |m| m.element(element))),
			(true, false) => self.emphasis("**", |m| m.element(element)),
			(false, true) => self.emphasis("*", |m| m.element(element)),
			_ => self.element(element),
		}
	}
}

pub fn parse(element: &Element, styles: &Styles) -> String {
	let mut markdown = Markdown {
		styles,
		paragraphs: Vec::new(),
		line: String::new(),
		open: Vec::new(),
		written: Vec::new(),
		just_closed: None,
	};
	markdown.element(element);
	markdown.end_line();
	markdown.paragraphs.join("\n\n")
}
