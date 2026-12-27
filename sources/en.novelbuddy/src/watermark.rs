use aidoku::alloc::{String, Vec};

const PAIRS: &[(char, char)] = &[
	('(', ')'),
	('[', ']'),
	('{', '}'),
	('\u{00AB}', '\u{00BB}'),
	('\u{201E}', '\u{201D}'),
	('\u{201F}', '\u{201D}'),
	('\u{2039}', '\u{203A}'),
	('\u{2045}', '\u{2046}'),
];

const SENTENCE_ENDS: &[char] = &[
	'.', '!', '?', '\u{203C}', '\u{203D}', '\u{2047}', '\u{2048}', '\u{2049}',
];

const MIN_SIDE: usize = 3;
const MIN_DOMAIN: usize = 6;
const MAX_EXT: usize = 8;

const MIN_LETTERS: usize = 3;
const MIN_SEPARATORS: usize = 3;
const MAX_SPELL_SPAN: usize = 512;

const MIN_FOREIGN: usize = 3;

fn pair_close(open: char) -> Option<char> {
	PAIRS.iter().find(|pair| pair.0 == open).map(|pair| pair.1)
}

fn pair_open(close: char) -> Option<char> {
	PAIRS.iter().find(|pair| pair.1 == close).map(|pair| pair.0)
}

fn is_pair_mark(ch: char) -> bool {
	pair_open(ch).is_some() || pair_close(ch).is_some()
}

fn holds_letter(span: &[char]) -> bool {
	span.iter().any(|ch| ch.is_alphabetic())
}

fn is_mark(ch: char) -> bool {
	!ch.is_alphanumeric()
}

fn is_sentence_end(ch: char) -> bool {
	SENTENCE_ENDS.contains(&ch)
}

const SENTENCE_MIDS: &[char] = &[
	',', ':', ';', '-', '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}',
	'\u{00B7}',
];

fn is_sentence_mark(ch: char) -> bool {
	is_sentence_end(ch) || SENTENCE_MIDS.contains(&ch)
}

const QUOTES: &[(char, char)] = &[
	('"', '"'),
	('\'', '\''),
	('\u{2018}', '\u{2019}'),
	('\u{201A}', '\u{2019}'),
	('\u{201C}', '\u{201D}'),
	('\u{201E}', '\u{201D}'),
	('\u{201F}', '\u{201D}'),
	('\u{00AB}', '\u{00BB}'),
	('\u{2039}', '\u{203A}'),
	('\u{2045}', '\u{2046}'),
];

fn is_closer_quote(ch: char) -> bool {
	QUOTES.iter().any(|(_, close)| *close == ch)
}

fn closes_sentence(text: &[char], at: usize) -> bool {
	if !is_sentence_end(text[at]) {
		return false;
	}
	let mut next = at + 1;
	while text
		.get(next)
		.is_some_and(|ch| !ch.is_alphanumeric() && !ch.is_whitespace() && !is_sentence_end(*ch))
	{
		next += 1;
	}
	text.get(next).is_some_and(|ch| ch.is_whitespace())
}

fn scan_close(text: &[char], open_at: usize) -> Option<usize> {
	let open = *text.get(open_at)?;
	let close = pair_close(open)?;
	let mut depth = 0usize;
	for (at, ch) in text.iter().enumerate().skip(open_at) {
		if *ch == open {
			depth += 1;
		} else if *ch == close {
			depth -= 1;
			if depth == 0 {
				return Some(at);
			}
		}
	}
	None
}

fn scan_open(text: &[char], close_at: usize) -> Option<usize> {
	let close = *text.get(close_at)?;
	let mut depth = 0usize;
	for at in (0..=close_at).rev() {
		if text[at] == close {
			depth += 1;
		} else if pair_close(text[at]) == Some(close) {
			depth -= 1;
			if depth == 0 {
				return Some(at);
			}
		}
	}
	None
}

fn scan_pairs(text: &[char]) -> Vec<(usize, usize)> {
	let mut stack: Vec<usize> = Vec::new();
	let mut found: Vec<(usize, usize)> = Vec::new();
	for (at, ch) in text.iter().enumerate() {
		if pair_close(*ch).is_some() {
			stack.push(at);
			continue;
		}
		let Some(&open) = stack.last() else { continue };
		if pair_close(text[open]) != Some(*ch) {
			continue;
		}
		stack.pop();
		found.push((open, at));
	}
	found
}

fn pair_of(text: &[char], start: usize, end: usize) -> Option<(usize, usize)> {
	let pairs = scan_pairs(text);
	let mut found: Vec<(usize, usize)> = Vec::with_capacity(pairs.len());
	found.extend(
		pairs
			.into_iter()
			.filter(|(open, close)| *open < start && *close >= end),
	);
	let mut before = start;
	while before > 0 {
		let ch = text[before - 1];
		if ch.is_alphanumeric() || is_sentence_end(ch) {
			break;
		}
		before -= 1;
		if pair_open(ch).is_some()
			&& let Some(open) = scan_open(text, before)
		{
			if !holds_letter(&text[open + 1..before]) {
				break;
			}
			found.push((open, before));
		}
	}
	let mut after = end;
	while after < text.len() {
		let ch = text[after];
		if ch.is_alphanumeric() || is_sentence_end(ch) {
			break;
		}
		if pair_close(ch).is_some()
			&& let Some(close) = scan_close(text, after)
		{
			if !holds_letter(&text[after + 1..close]) {
				break;
			}
			found.push((after, close));
		}
		after += 1;
	}
	found
		.into_iter()
		.filter(|(open, close)| holds_letter(&text[open + 1..*close]))
		.max_by_key(|(open, close)| close - open)
}

fn carried(text: &[char], start: usize, end: usize) -> (usize, usize) {
	let mut left = start;
	while left > 0 && is_mark(text[left - 1]) && !is_sentence_end(text[left - 1]) {
		left -= 1;
	}
	let mut right = end;
	while right < text.len() && is_mark(text[right]) {
		let ends = is_sentence_end(text[right]);
		right += 1;
		if ends {
			while right < text.len() && is_sentence_end(text[right]) {
				right += 1;
			}
			while right < text.len()
				&& is_mark(text[right])
				&& !text[right].is_whitespace()
				&& pair_close(text[right]).is_none()
			{
				right += 1;
			}
			break;
		}
	}
	(left, right)
}

fn squash(text: &mut Vec<char>, at: usize) -> usize {
	let mut left = at;
	while left > 0 && text[left - 1].is_whitespace() {
		left -= 1;
	}
	let mut right = at;
	while right < text.len() && text[right].is_whitespace() {
		right += 1;
	}
	let join = left > 0 && right < text.len();
	text.drain(left..right);
	if join {
		text.insert(left, ' ');
		return left + 1;
	}
	left
}

fn spelled_span(text: &[char], start: usize, end: usize) -> (usize, usize) {
	let (left, right) = carried(text, start, end);
	let wears = |at: usize| {
		let inside = if pair_close(text[at]).is_some() {
			scan_close(text, at).map(|close| (at + 1, close))
		} else {
			pair_open(text[at]).and_then(|_| scan_open(text, at).map(|open| (open + 1, at)))
		};
		match inside {
			Some((lo, hi)) => holds_letter(&text[lo..hi]),
			None => true,
		}
	};
	let mut left_marks: Vec<usize> = Vec::new();
	for at in (left..start).rev() {
		if text[at].is_whitespace() {
			continue;
		}
		if is_pair_mark(text[at]) && !wears(at) {
			break;
		}
		if wears(at) {
			left_marks.push(at);
		}
	}
	left_marks.reverse();
	let mut right_marks: Vec<usize> = Vec::new();
	for (offset, ch) in text[end..right].iter().enumerate() {
		let at = end + offset;
		if ch.is_whitespace() {
			continue;
		}
		if is_pair_mark(*ch) && !wears(at) {
			break;
		}
		if wears(at) {
			right_marks.push(at);
		}
	}
	let turns = left_marks.len().min(right_marks.len());
	let from = if turns > 0 {
		left_marks[left_marks.len() - turns]
	} else {
		start
	};
	let to = if turns > 0 {
		right_marks[turns - 1] + 1
	} else {
		end
	};
	if left_marks.is_empty() && !right_marks.is_empty() {
		return (start, right_marks[right_marks.len() - 1] + 1);
	}
	if right_marks.is_empty() && !left_marks.is_empty() {
		return (left_marks[0], end);
	}
	(from, to)
}

enum Spell {
	Hit((usize, usize)),
	Over(usize),
	Miss,
}

fn spelled_word(text: &[char], at: usize) -> Spell {
	if !text.get(at).is_some_and(|ch| ch.is_alphabetic()) {
		return Spell::Miss;
	}
	if at > 0 && text[at - 1].is_alphanumeric() {
		return Spell::Miss;
	}
	if at > 1 && matches!(text[at - 1], '\'' | '\u{2019}') && text[at - 2].is_alphabetic() {
		return Spell::Miss;
	}
	let mut letters = 0usize;
	let mut separators = 0usize;
	let mut blank_gap: Option<bool> = None;
	let mut cursor = at;
	let mut end = at;
	let mut over = false;
	while let Some(ch) = text.get(cursor) {
		if cursor - at >= MAX_SPELL_SPAN {
			over = true;
		}
		if !ch.is_alphabetic() {
			break;
		}
		if text
			.get(cursor + 1)
			.is_some_and(|next| next.is_alphanumeric())
		{
			break;
		}
		letters += 1;
		end = cursor + 1;
		let mut next = cursor + 1;
		while text.get(next).is_some_and(|ch| is_mark(*ch)) {
			next += 1;
		}
		if next == cursor + 1 || !text.get(next).is_some_and(|ch| ch.is_alphabetic()) {
			break;
		}
		if text[cursor + 1..next].iter().any(|ch| is_pair_mark(*ch)) {
			break;
		}
		if text.get(next + 1).is_some_and(|ch| ch.is_alphanumeric()) {
			break;
		}
		if text[cursor + 1..next]
			.windows(2)
			.any(|pair| pair == ['.', '.'])
		{
			break;
		}
		if text[cursor + 1..next].contains(&'.')
			&& text[cursor + 1..next].iter().any(|ch| ch.is_whitespace())
			&& text.get(next + 1).is_some_and(|ch| *ch == '.')
		{
			break;
		}
		let gap = &text[cursor + 1..next];
		let ws = gap.iter().filter(|ch| ch.is_whitespace()).count();
		if ws != 0 && ws != gap.len() {
			break;
		}
		let blank = ws != 0;
		match blank_gap {
			None => blank_gap = Some(blank),
			Some(first) if first != blank => break,
			_ => {}
		}
		separators += next - (cursor + 1);
		cursor = next;
	}
	if over {
		return Spell::Over(end);
	}
	if letters < MIN_LETTERS || separators < MIN_SEPARATORS {
		return Spell::Miss;
	}
	let mut stutter = true;
	let mut vowels = true;
	for ch in &text[at..end] {
		if !ch.is_alphabetic() {
			continue;
		}
		if *ch != text[at] {
			stutter = false;
		}
		if !matches!(ch.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u') {
			vowels = false;
		}
	}
	if stutter || vowels {
		Spell::Miss
	} else {
		Spell::Hit((at, end))
	}
}

fn removal_span(text: &[char], start: usize, end: usize, base: (usize, usize)) -> (usize, usize) {
	match pair_of(text, start, end) {
		Some((open, close)) => (base.0.min(open), base.1.max(close + 1)),
		None => base,
	}
}

fn plain_view(text: &[char]) -> (Vec<char>, Vec<usize>) {
	let mut unescaped: Vec<usize> = Vec::with_capacity(text.len());
	for at in 0..text.len() {
		if !(text[at] == '\\' && text.get(at + 1).is_some_and(|ch| !ch.is_alphanumeric())) {
			unescaped.push(at);
		}
	}
	let view: Vec<char> = unescaped.iter().map(|at| text[*at]).collect();
	let mut hidden = Vec::with_capacity(view.len());
	hidden.resize(view.len(), false);
	for at in 0..view.len() {
		let Some(close) = pair_close(view[at]) else {
			continue;
		};
		if at + 2 < view.len() && view[at + 1].is_alphabetic() && view[at + 2] == close {
			hidden[at] = true;
			hidden[at + 2] = true;
		}
	}
	let mut plain: Vec<char> = Vec::with_capacity(text.len());
	let mut map: Vec<usize> = Vec::with_capacity(text.len());
	for at in 0..view.len() {
		if hidden[at] {
			continue;
		}
		plain.push(view[at]);
		map.push(unescaped[at]);
	}
	(plain, map)
}

fn source_span(text: &[char], map: &[usize], from: usize, to: usize) -> (usize, usize) {
	let mut start = map.get(from).copied().unwrap_or(text.len());
	if start > 0
		&& pair_close(text[start - 1]).is_some()
		&& scan_close(text, start - 1).is_some_and(|close| close > start)
	{
		start -= 1;
	}
	if start > 0
		&& text[start - 1] == '\\'
		&& text.get(start).is_some_and(|ch| !ch.is_alphanumeric())
	{
		start -= 1;
	}
	let mut end = if to < map.len() { map[to] } else { text.len() };
	while end > 0 && text[end - 1] == '\\' && text.get(end).is_some_and(|ch| !ch.is_alphanumeric())
	{
		end -= 1;
	}
	if end > 0
		&& end < text.len()
		&& pair_close(text[end - 1]).is_some()
		&& let Some(close) = scan_close(text, end - 1)
		&& close >= end
	{
		if end >= 2 && is_sentence_end(text[end - 2]) {
			end -= 1;
		} else {
			end = close + 1;
		}
	}
	(start, end)
}

fn foreign_letters(text: &[char]) -> usize {
	text.iter()
		.filter(|ch| ch.is_alphabetic() && !is_prose(**ch))
		.count()
}

fn foreign_word(text: &[char], at: usize) -> Option<(usize, usize)> {
	if at > 0 && text[at - 1].is_alphanumeric() {
		return None;
	}
	let mut end = at;
	while end < text.len() && text[end].is_alphanumeric() {
		end += 1;
	}
	if end == at {
		return None;
	}
	let word = &text[at..end];
	let foreign = foreign_letters(word);
	let letters = word.iter().filter(|ch| ch.is_alphabetic()).count();
	let ascii = word.iter().filter(|ch| ch.is_ascii_alphabetic()).count();
	let cjk = word
		.iter()
		.all(|ch| !ch.is_alphabetic() || is_prose(*ch) || is_cjk(*ch));
	let ratio = letters >= 2 && foreign * 2 >= letters - 1 && !cjk && {
		let (from, to) = sentence_span(text, at);
		english_words_outside(text, from, to, (at, end)) <= 2
	};
	let spike = ascii >= 5 && foreign >= 1 && foreign * 4 <= letters && {
		let (from, to) = sentence_span(text, at);
		!(from..=to.min(text.len() - 1)).any(|i| is_sentence_end(text[i]))
	};
	let non_ascii = word
		.iter()
		.filter(|ch| !ch.is_ascii() && ch.is_alphabetic())
		.count();
	let accented = !cjk && letters >= 6 && non_ascii * 2 >= letters;
	((foreign >= MIN_FOREIGN) || ratio || spike || accented).then_some((at, end))
}

fn english_words_outside(text: &[char], from: usize, to: usize, skip: (usize, usize)) -> usize {
	let mut words = 0;
	let mut in_word = false;
	for (i, ch) in text[from..=to.min(text.len() - 1)].iter().enumerate() {
		let pos = from + i;
		if pos >= skip.0 && pos < skip.1 {
			continue;
		}
		if ch.is_ascii_alphabetic() {
			if !in_word {
				words += 1;
				in_word = true;
			}
		} else {
			in_word = false;
		}
	}
	words
}

fn is_cjk(ch: char) -> bool {
	let c = u32::from(ch);
	(0x1100..=0x11FF).contains(&c)
		|| (0x2E80..=0x2FFF).contains(&c)
		|| (0x3040..=0x30FF).contains(&c)
		|| (0x3400..=0x4DBF).contains(&c)
		|| (0x4E00..=0x9FFF).contains(&c)
		|| (0xA960..=0xA97F).contains(&c)
		|| (0xAC00..=0xD7AF).contains(&c)
		|| (0xF900..=0xFAFF).contains(&c)
}

fn is_prose(ch: char) -> bool {
	let c = u32::from(ch);
	ch.is_whitespace()
		|| (0x0000..=0x007F).contains(&c)
		|| (0x0080..=0x00FF).contains(&c)
		|| (0x0100..=0x024F).contains(&c)
		|| (0x2000..=0x206F).contains(&c)
}

fn strip_with(
	line: &str,
	find: impl Fn(&[char], &[usize], &[char]) -> Option<(usize, usize)>,
	base: impl Fn(&[char], &[usize], &[char], usize, usize) -> (usize, usize),
) -> String {
	let mut text: Vec<char> = line.chars().collect();
	loop {
		let (plain, map) = plain_view(&text);
		let Some((start, end)) = find(&plain, &map, &text) else {
			break;
		};
		let base_span = base(&plain, &map, &text, start, end);
		let span = removal_span(&plain, start, end, base_span);
		let pair_taken = span != base_span;
		let (from, to) = source_span(&text, &map, span.0, span.1);
		if to <= from {
			break;
		}
		let consumed_end = text[from..to]
			.iter()
			.enumerate()
			.any(|(i, ch)| is_sentence_end(*ch) && closes_sentence(&text, from + i))
			|| is_sentence_end(text[to - 1]);
		let mut at = from;
		let mut to = to;
		let mut removed = false;
		while at < to {
			if text[at] == IMAGE_HOLD {
				at += 1;
				continue;
			}
			let stop = text[at..to]
				.iter()
				.position(|ch| *ch == IMAGE_HOLD)
				.map_or(to, |rel| at + rel);
			text.drain(at..stop);
			to -= stop - at;
			removed = true;
			at = stop;
		}
		if !removed {
			break;
		}
		let resume = squash(&mut text, from);
		if consumed_end || pair_taken {
			continue;
		}
		let Some(open) = (resume..text.len()).find(|&at| !text[at].is_whitespace()) else {
			continue;
		};
		if pair_close(text[open]).is_some()
			&& let Some(close) = scan_close(&text, open)
			&& holds_letter(&text[open + 1..close])
		{
			text.drain(open..=close);
			squash(&mut text, open);
		}
	}
	text.into_iter().collect()
}

fn strip_foreign(line: &str) -> String {
	if !line.chars().any(|ch| !is_prose(ch)) {
		return line.into();
	}
	strip_with(
		line,
		|plain, _, _| (0..plain.len()).find_map(|at| foreign_word(plain, at)),
		|plain, _, _, start, end| {
			let foreign = foreign_letters(&plain[start..end]);
			let (from, to) = sentence_span(plain, start);
			let words = english_words_outside(plain, from, to, (start, end));
			if foreign < MIN_FOREIGN || words <= 3 {
				sentence_base(plain, start)
			} else {
				spelled_span(plain, start, end)
			}
		},
	)
}

fn strip_spelled(line: &str) -> String {
	strip_with(
		line,
		|plain, _, _| {
			let mut at = 0;
			while at < plain.len() {
				match spelled_word(plain, at) {
					Spell::Hit(span) => return Some(span),
					Spell::Over(end) => at = end.max(at + 1),
					Spell::Miss => at += 1,
				}
			}
			None
		},
		|plain, _, _, start, end| spelled_span(plain, start, end),
	)
}

fn first_site(plain: &[char], map: &[usize], source: &[char]) -> Option<(usize, usize)> {
	let mut kept: Vec<usize> = Vec::with_capacity(plain.len());
	let mut view: Vec<char> = Vec::with_capacity(plain.len());
	for (at, ch) in plain.iter().enumerate() {
		if !matches!(ch, '(' | ')') {
			kept.push(at);
			view.push(*ch);
		}
	}
	let mut search_from = 0;
	while let Some((v_start, v_dot, v_end)) =
		(search_from..view.len()).find_map(|at| dot_site(&view, at))
	{
		let src_dot = map[kept[v_dot]];
		let mut after = src_dot + 1;
		let mut escaped = false;
		while matches!(source.get(after), Some(')') | Some('\\')) {
			escaped |= source[after] == '\\';
			after += 1;
		}
		if source.get(after) == Some(&'(') && !escaped {
			search_from = v_dot + 1;
			continue;
		}
		let start = kept[v_start];
		let end = kept[v_end - 1] + 1;
		let mut linked = plain[start..end].windows(2).any(|pair| pair == [']', '(']);
		if !linked {
			let mut probe = start;
			let mut depth = 0;
			while probe > 0 {
				let prev = plain[probe - 1];
				if prev == ')' {
					depth += 1;
				} else if prev == '(' {
					if depth > 0 {
						depth -= 1;
					} else if probe >= 2 && plain[probe - 2] == ']' {
						linked = true;
						break;
					}
				}
				probe -= 1;
			}
		}
		if linked {
			search_from = v_dot + 1;
			continue;
		}
		return Some((start, end));
	}
	None
}

fn dot_site(view: &[char], dot: usize) -> Option<(usize, usize, usize)> {
	if view.get(dot) != Some(&'.') {
		return None;
	}
	let mut start = dot;
	while start > 0 {
		let ch = view[start - 1];
		let wrap = matches!(ch, '<' | '>') || is_quote(ch);
		if ch.is_whitespace() || ch == '.' || wrap {
			break;
		}
		start -= 1;
	}
	let mut domain = &view[start..dot];
	if let Some(offset) = domain
		.windows(3)
		.position(|window| window == [':', '/', '/'])
	{
		domain = &view[start + offset + 3..dot];
	}
	let letters = domain
		.iter()
		.filter(|ch| ch.is_alphabetic())
		.take(MIN_SIDE)
		.count();
	if domain.len() < MIN_DOMAIN
		|| letters < MIN_SIDE
		|| !domain
			.iter()
			.all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '\\' | '/'))
	{
		return None;
	}
	let mut first_at = dot + 1;
	while view.get(first_at) == Some(&'\\') {
		first_at += 1;
	}
	let first = *view.get(first_at)?;
	if !first.is_alphabetic() || !first.is_lowercase() {
		return None;
	}
	let mut end = first_at + 1;
	while end < view.len() && (view[end].is_alphanumeric() || view[end] == '\\') {
		end += 1;
	}
	while end > first_at && view[end - 1] == '\\' {
		end -= 1;
	}
	let y_len = end - first_at;
	if !(MIN_SIDE..=MAX_EXT).contains(&y_len) && !(y_len == 2 && view.get(end) == Some(&'/')) {
		return None;
	}
	Some((start, dot, end))
}

fn sentence_span(text: &[char], at: usize) -> (usize, usize) {
	let mut start = 0;
	let mut quotes_before = text[..at].iter().filter(|ch| **ch == '"').count();
	for candidate in (0..at).rev() {
		if text[candidate] == '"' {
			quotes_before -= 1;
		}
		if text[candidate] == '"' && quotes_before % 2 == 1 {
			start = candidate + 1;
			while start < text.len() && text[start].is_whitespace() {
				start += 1;
			}
			break;
		}
		if closes_sentence(text, candidate) {
			start = candidate + 1;
			while start < text.len()
				&& !text[start].is_alphanumeric()
				&& !text[start].is_whitespace()
				&& !is_sentence_end(text[start])
			{
				start += 1;
			}
			while start < text.len() && text[start].is_whitespace() {
				start += 1;
			}
			break;
		}
	}
	let mut end = (at..text.len())
		.find(|candidate| closes_sentence(text, *candidate))
		.unwrap_or(text.len() - 1);
	while end + 1 < text.len() {
		let next = text[end + 1];
		if next.is_alphanumeric()
			|| next.is_whitespace()
			|| is_sentence_end(next)
			|| pair_close(next).is_some()
		{
			break;
		}
		end += 1;
	}
	(start, end)
}

fn sentence_base(plain: &[char], start: usize) -> (usize, usize) {
	let (from, to) = sentence_span(plain, start);
	let before_at = plain[..start].iter().rposition(|ch| !ch.is_whitespace());
	let closer = before_at.is_some_and(|at| {
		let quote = plain[at];
		is_closer_quote(quote)
			&& (quote != '"' && quote != '\''
				|| plain[..at].iter().filter(|ch| **ch == quote).count() % 2 == 1)
	});
	if closer {
		(start, to + 1)
	} else {
		(from, to + 1)
	}
}

fn strip_site(line: &str) -> String {
	strip_with(line, first_site, |plain, map, source, start, end| {
		if let Some(dot) = glued_credit(plain, map, source, start, end) {
			return (dot + 1, end);
		}
		sentence_base(plain, start)
	})
}

fn glued_credit(
	plain: &[char],
	map: &[usize],
	source: &[char],
	start: usize,
	end: usize,
) -> Option<usize> {
	let rel = plain[start..end].iter().position(|ch| *ch == '.')?;
	let dot = start + rel;
	let domain = &plain[start..dot];
	let ext = &plain[dot + 1..end];
	if !ext.iter().any(|ch| ch.is_alphabetic() && !is_prose(*ch)) {
		return None;
	}
	if domain.iter().any(|ch| ch.is_alphabetic() && !is_prose(*ch)) {
		return None;
	}
	let src_start = map.get(start).copied().unwrap_or(source.len());
	let src_dot = map.get(dot).copied().unwrap_or(source.len());
	let mut domain_src = &source[src_start..src_dot];
	if domain_src.last() != Some(&'\\') {
		return None;
	}
	domain_src = &domain_src[..domain_src.len() - 1];
	if domain_src.iter().any(|ch| matches!(ch, '\\' | '(' | ')')) {
		return None;
	}
	if plain[end..].iter().any(|ch| !ch.is_whitespace()) {
		return None;
	}
	let mut probe = src_start;
	while probe > 0 && source[probe - 1].is_whitespace() {
		probe -= 1;
	}
	if probe == 0 || is_sentence_end(source[probe - 1]) {
		return None;
	}
	Some(dot)
}

fn is_quote(ch: char) -> bool {
	QUOTES
		.iter()
		.any(|(open, close)| *open == ch || *close == ch)
}

fn is_frame_mark(ch: char) -> bool {
	!ch.is_alphanumeric()
		&& !ch.is_whitespace()
		&& ch != IMAGE_HOLD
		&& !is_pair_mark(ch)
		&& !is_quote(ch)
}
fn is_exotic_mark(ch: char) -> bool {
	!ch.is_alphanumeric() && ch != IMAGE_HOLD && !is_prose(ch)
}

fn framed(text: &[char]) -> Option<(usize, usize)> {
	let skip_ws = |from: usize| {
		from + text[from..]
			.iter()
			.take_while(|ch| ch.is_whitespace())
			.count()
	};
	let mut at = 0;
	while at < text.len() {
		let mark = text[at];
		if !is_frame_mark(mark) {
			at += 1;
			continue;
		}
		let left_end = at + text[at..].iter().take_while(|ch| **ch == mark).count();
		let word_at = skip_ws(left_end);
		let word_end = word_at
			+ text[word_at..]
				.iter()
				.take_while(|ch| ch.is_alphanumeric())
				.count();
		let frame = if word_end > word_at {
			let word = &text[word_at..word_end];
			let foreign = foreign_letters(word);
			let ascii = word.iter().filter(|ch| ch.is_ascii_alphabetic()).count();
			let close_at = skip_ws(word_end);
			(foreign > 0 && ascii >= foreign && !is_sentence_mark(mark))
				.then(|| text.get(close_at).copied())
				.flatten()
				.filter(|close| is_frame_mark(*close) && !is_sentence_mark(*close))
				.map(|close| (close_at, close))
		} else if word_at > left_end && is_exotic_mark(mark) && text.get(word_at) == Some(&mark) {
			Some((word_at, mark))
		} else {
			None
		};
		if let Some((close_at, close)) = frame {
			let close_end = close_at
				+ text[close_at..]
					.iter()
					.take_while(|ch| **ch == close)
					.count();
			return Some((at, close_end));
		}
		at = left_end;
	}
	None
}

fn strip_framed(line: &str) -> String {
	if !line.chars().any(|ch| !is_prose(ch)) {
		return line.into();
	}
	strip_with(
		line,
		|plain, _, _| framed(plain),
		|_, _, _, start, end| (start, end),
	)
}

const IMAGE_HOLD: char = '\u{FFFC}';

pub fn strip(block: &str) -> String {
	let (view, images) = hold_images(block);
	let stripped = strip_lines(&view);
	let released = release_images(&stripped, &images);
	if released.trim().is_empty() && !images.is_empty() {
		return images.join("\n\n");
	}
	released
}

fn hold_images(block: &str) -> (String, Vec<String>) {
	let mut view = String::new();
	let mut images: Vec<String> = Vec::new();
	let mut rest = block;
	while let Some(at) = rest.find("![](") {
		let end = rest[at..]
			.find(')')
			.map_or(rest.len(), |close| at + close + 1);
		view.push_str(&rest[..at]);
		view.push(IMAGE_HOLD);
		images.push(String::from(&rest[at..end]));
		rest = &rest[end..];
	}
	view.push_str(rest);
	(view, images)
}

fn release_images(view: &str, images: &[String]) -> String {
	let mut released = String::new();
	let mut next = images.iter();
	for c in view.chars() {
		if c == IMAGE_HOLD
			&& let Some(image) = next.next()
		{
			released.push_str(image);
			continue;
		}
		released.push(c);
	}
	released
}

fn strip_lines(block: &str) -> String {
	let mut kept: Vec<String> = Vec::new();
	for line in block.lines() {
		let bytes = line.as_bytes();
		let mut split = 0usize;
		while let Some(&byte) = bytes.get(split) {
			match byte {
				b'>' | b' ' => split += 1,
				b'-' | b'*' | b'+' if bytes.get(split + 1) == Some(&b' ') => split += 1,
				_ => break,
			}
		}
		let (mut marker, body) = line.split_at(split);
		let mut cleaned = strip_framed(&strip_foreign(&strip_spelled(&strip_site(body))));
		if cleaned == body {
			let raw = strip_framed(line);
			if raw == line {
				kept.push(line.into());
				continue;
			}
			marker = "";
			cleaned = raw;
		} else if !marker.is_empty() {
			let mut joined = String::from(marker);
			joined.push_str(&cleaned);
			let framed = strip_framed(&joined);
			if framed != joined {
				marker = "";
				cleaned = framed;
			}
		}
		let cleaned = cleaned.trim();
		if cleaned.is_empty()
			|| !cleaned
				.chars()
				.any(|ch| ch.is_alphanumeric() || ch == IMAGE_HOLD)
		{
			continue;
		}
		let mut joined = String::from(marker);
		joined.push_str(cleaned);
		if line.ends_with("  ") {
			joined.push_str("  ");
		}
		kept.push(joined);
	}
	let mut out = kept.join("\n");
	let end = out.trim_end().len();
	out.truncate(end);
	out
}

#[cfg(test)]
mod tests {
	use super::{PAIRS, QUOTES, SENTENCE_ENDS, is_closer_quote, pair_close, strip};
	use aidoku::alloc::{String, Vec};
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn a_spelled_credit_goes_in_every_corpus_style() {
		assert_eq!(
			strip("Even {N*o*v*e*l*i*g*h*t} Punchnoi failed to keep up."),
			"Even Punchnoi failed to keep up."
		);
		assert_eq!(
			strip("Look. [N O V E L I G H T] Even the maids looked."),
			"Look. Even the maids looked."
		);
		assert_eq!(
			strip("I could /N_o_v_e_l_i_g_h_t/ see all of the water."),
			"I could see all of the water."
		);
		assert_eq!(
			strip("Stella had <<N.o.v.e.l.i.g.h.t>> mine."),
			"Stella had mine."
		);
	}

	#[aidoku_test]
	fn the_floor_is_three_letters_and_three_separators() {
		assert_eq!(strip("He kept [f-r-e-e] as is"), "He kept as is");
		assert_eq!(strip("He kept [f-r-e] as is"), "He kept [f-r-e] as is");
		assert_eq!(strip("He kept [f-r e] as is"), "He kept [f-r e] as is");
		assert_eq!(strip("I a m h"), "");
		assert_eq!(strip("I a m"), "I a m");
	}

	#[aidoku_test]
	fn the_pair_goes_whether_it_wraps_or_sits_beside() {
		assert_eq!(strip("(f-r-e-e) here"), "here");
		assert_eq!(strip("He said (f-r-e-e) loudly"), "He said loudly");
		assert_eq!(strip("(note) f-r-e-e here"), "here");
		assert_eq!(strip("f-r-e-e (note) here"), "here");
		assert_eq!(strip("\u{AB}f-r-e-e\u{BB} here"), "here");
		assert_eq!(strip("\u{201C}f-r-e-e\u{201D} here"), "here");
		assert_eq!(strip("\u{2045}f-r-e-e\u{2046} here"), "here");
	}

	#[aidoku_test]
	fn the_pair_worn_between_the_marks_leaves_with_the_run() {
		assert_eq!(
			strip("Yeah, * Nоvеlігһt * (Official version) there was no other way..."),
			"Yeah there was no other way..."
		);
		assert_eq!(
			strip(
				r#"Yeah\, * Nоvеlігһt * \(Official version\) there was no other way to describe it\."#
			),
			r#"Yeah there was no other way to describe it\."#
		);
		assert_eq!(strip("X, (f-r-e-e) * here"), "X here");
	}

	#[aidoku_test]
	fn a_pair_holding_no_letter_is_text() {
		assert_eq!(strip("Your Contribution: <>"), "Your Contribution: <>");
		assert_eq!(
			strip("The title (99) continues"),
			"The title (99) continues"
		);
	}

	#[aidoku_test]
	fn prose_a_stat_line_and_a_translator_tag_stay() {
		assert_eq!(
			strip("He kept five of them as is"),
			"He kept five of them as is"
		);
		assert_eq!(
			strip("Strength: 3.8 -> 3.9 (+0.1)"),
			"Strength: 3.8 -> 3.9 (+0.1)"
		);
		assert_eq!(
			strip("[T/N: Great Hall -> Temple]"),
			"[T/N: Great Hall -> Temple]"
		);
	}

	#[aidoku_test]
	fn a_contraction_keeps_its_apostrophe() {
		assert_eq!(
			strip("it wasn't \u{B0}* N  v  l  i  g  h  t *\u{B0} normal"),
			"it wasn't normal"
		);
	}

	#[aidoku_test]
	fn the_run_needs_no_marks_around_it() {
		assert_eq!(
			strip("it wasn't N  v  l  i  g  h  t normal"),
			"it wasn't normal"
		);
		assert_eq!(strip("N  v  l  i  g  h  t was here"), "was here");
		assert_eq!(strip("it wasn't N  v  l  i  g  h  t"), "it wasn't");
	}

	#[aidoku_test]
	fn a_gap_is_not_a_spelling() {
		assert_eq!(strip("a-b-c-dog"), "a-b-c-dog");
		assert_eq!(strip("a-b-c-d"), "");
		assert_eq!(
			strip("We chose a - b - c next."),
			"We chose a - b - c next."
		);
	}

	#[aidoku_test]
	fn the_pair_marks_go_with_the_letter_they_wrapped() {
		assert_eq!(strip("(f)-r-e-e here"), "here");
		assert_eq!(strip("(a) (b) N  v  l  i  g  h  t here"), "here");
	}

	#[aidoku_test]
	fn an_escape_stays_with_the_mark_it_protects() {
		assert_eq!(strip("X /f-r-e-e/\\*italic*"), "X \\*italic*");
	}

	#[aidoku_test]
	fn the_url_span_stops_at_the_last_url_character() {
		assert_eq!(
			strip("Before. (A note. Read frewebnovel.com). After."),
			"Before. After."
		);
	}

	#[aidoku_test]
	fn a_domain_shorter_than_six_is_not_a_site() {
		let line = "That wasn't what had made Rain\\.exe crash\\.";
		assert_eq!(strip(line), line);
		assert_eq!(strip("See novel-fire.xyz for more."), "");
	}

	#[aidoku_test]
	fn a_stutter_and_a_vowel_list_stay_text() {
		let stutter = "\"Uhh... Miss Witch\\, I\\- I\\- I think you've been mistaken...\\. Here\\, I even have the warranty I got from 'Zemernai'...\"";
		assert_eq!(strip(stutter), stutter);
		let vowels = " Her lips quivered\\, forming silent a\\, e\\, i\\, o\\, u's\\, as if she couldn't decide what to say next\\.";
		assert_eq!(strip(vowels), vowels);
	}

	#[aidoku_test]
	fn a_dotted_glitch_line_is_not_a_spelling() {
		let glitch = " L\\.\\.\\.o\\.\\.\\.s\\.\\.\\.i\\.\\.\\.n\\.\\.\\.g\\.\\.\\.\\.\\.\\.c\\.\\.\\.o\\.\\.\\.n\\.\\.\\.n\\.\\.\\.e\\.\\.\\.c\\.\\.\\.t\\.\\.\\.i\\.\\.\\.o\\.\\.\\.n";
		assert_eq!(strip(glitch), glitch);
	}

	#[aidoku_test]
	fn a_quote_keeps_its_marker_when_the_body_survives() {
		assert_eq!(
			strip("> Read freweovel.com now. The gate opened."),
			"> The gate opened."
		);
		assert_eq!(strip("> Read freweovel.com now."), "");
	}

	#[aidoku_test]
	fn a_hard_break_survives_an_edited_line() {
		assert_eq!(
			strip("Read freweovel.com now. The gate opened.  \nShe ran."),
			"The gate opened.  \nShe ran."
		);
	}

	#[aidoku_test]
	fn a_dialogue_before_a_credit_sentence_stays() {
		assert_eq!(
			strip("He said \"Go.\" Read frewebnovel.com now."),
			"He said \"Go.\""
		);
		assert_eq!(
			strip("He said \"Hi there\" Read freweovel.com now."),
			"He said \"Hi there\""
		);
		assert_eq!(strip("<<Wait.>> frewebnovel.com"), "<<Wait.>>");
		assert_eq!(strip("Visit \"frewebnovel.com\" for more."), "");
		assert_eq!(strip("Visit 'frewebnovel.com' for more."), "");
	}

	#[aidoku_test]
	fn initials_are_not_a_spelling() {
		assert_eq!(
			strip("J. R. R. Tolkien arrived."),
			"J. R. R. Tolkien arrived."
		);
		assert_eq!(strip("N.o.v.e.l.i.g.h.t done"), "done");
	}

	#[aidoku_test]
	fn a_domain_token_may_label_a_path() {
		assert_eq!(strip("See docs/index.html for it."), "");
		assert_eq!(
			strip("Rain.exe crashed the build."),
			"Rain.exe crashed the build."
		);
	}

	#[aidoku_test]
	fn a_scheme_names_the_host_and_a_path_names_the_extension() {
		assert_eq!(strip("Read more at https://freweovel.com/chapter-1."), "");
		assert_eq!(strip("Read more at freweovel.co/chapter-1."), "");
		assert_eq!(
			strip("focusboost.sh: 600 points shifted"),
			"focusboost.sh: 600 points shifted"
		);
	}

	#[aidoku_test]
	fn a_sentence_end_inside_the_range_stops_the_pair_step() {
		assert_eq!(
			strip("Read (frewebnovel.com. Mirror.) (The gate opened.)"),
			"(The gate opened.)"
		);
	}

	#[aidoku_test]
	fn a_letterless_pair_beside_a_credit_stays() {
		assert_eq!(strip("X /f-r-e-e/ (99) remained."), "X (99) remained.");
		assert_eq!(strip("X (99) f-r-e-e here"), "X (99) here");
		assert_eq!(strip("X f-r-e-e () (note) here"), "X () (note) here");
		assert_eq!(strip("(note) () f-r-e-e here"), "(note) () here");
	}

	#[aidoku_test]
	fn a_shaped_credit_is_read_without_a_name_list() {
		assert_eq!(
			strip("The sourc𝗲 of this content is fre\\(e\\)webnovel"),
			""
		);
		assert_eq!(
			strip("The source of this c𝓸ntent is fr\\(e\\)𝒆webnovel"),
			""
		);
		assert_eq!(strip("Read latest chapters at f\\(r\\)eewebnov𝒆l Only"), "");
		assert_eq!(strip("\"\u{ACA}\u{17A9}*\u{419}\u{1F4D}<\u{E2B}\""), "");
		assert_eq!(
			strip(" Only Punchnoi\\, the Iron Fist\\, managed to keep pace with her—barely\\."),
			" Only Punchnoi\\, the Iron Fist\\, managed to keep pace with her—barely\\."
		);
		assert_eq!(
			strip(
				"This story has been stolen from novelbuddy\\. If you read it on Amazon\\, please report it"
			),
			"This story has been stolen from novelbuddy\\. If you read it on Amazon\\, please report it"
		);
		assert_eq!(strip("요승\\(妖僧\\)"), "요승\\(妖僧\\)");
		assert_eq!(strip("He is \u{043D}ew here."), "He is \u{043D}ew here.");
		assert_eq!(
			strip("My username is freewebnovel123."),
			"My username is freewebnovel123."
		);
		assert_eq!(
			strip("Ask about \u{416}\u{416} X"),
			"Ask about \u{416}\u{416} X"
		);
		assert_eq!(
			strip("The guard said welc\u{1D44C}me and opened the gate."),
			"The guard said welc\u{1D44C}me and opened the gate."
		);
	}

	#[aidoku_test]
	fn a_run_consumes_the_whole_punctuation_cluster() {
		assert_eq!(strip("X f-r-e-e... here"), "X here");
		assert_eq!(strip("X f-r-e-e!? here"), "X here");
		assert_eq!(strip("X f-r-e-e.!+ here"), "X here");
	}

	#[aidoku_test]
	fn a_huge_run_is_left_alone() {
		let mut line = String::from("a");
		while line.len() < 8192 {
			line.push_str(" a");
		}
		assert_eq!(strip(&line), line);
	}

	#[aidoku_test]
	fn a_run_past_the_cap_is_left_whole() {
		let mut line = String::from("b");
		for i in 1..257 {
			line.push(' ');
			line.push(if i % 2 == 0 { 'b' } else { 'a' });
		}
		assert_eq!(strip(&line), line);
		let mut with_credit = line.clone();
		with_credit.push_str(" and [f-r-e-e] here");
		let mut expected = line.clone();
		expected.push_str(" and here");
		assert_eq!(strip(&with_credit), expected);
	}

	#[aidoku_test]
	fn a_letterless_pair_and_a_backslash_run_are_text() {
		assert_eq!(strip("X f-r-e-e ()! here"), "X ()! here");
		assert_eq!(strip("X ! () f-r-e-e here"), "X ! () here");
		assert_eq!(strip("X /f-r-e-e/\\*italic*"), "X \\*italic*");
		assert_eq!(strip("X /f-r-e-e/\\\\*italic*"), "X \\\\*italic*");
	}

	#[aidoku_test]
	fn the_sentence_quote_and_the_line_prefix_stay() {
		assert_eq!(
			strip("\"Read frewebnovel.com now.\" The gate opened."),
			"The gate opened."
		);
		assert_eq!(
			strip("He said \"Go.\" Read frewebnovel.com now."),
			"He said \"Go.\""
		);
		assert_eq!(strip("Read frewebnovel.com.( Next) here"), "( Next) here");
		assert_eq!(
			strip("Read frewebnovel.com.\u{201D} Then she left."),
			"Then she left."
		);
		assert_eq!(strip("- f--r-e Story continues."), "- Story continues.");
		assert_eq!(
			strip("> > Read freweovel.com now. The gate opened."),
			"> > The gate opened."
		);
	}

	#[aidoku_test]
	fn a_source_span_repair_keeps_letterless_and_next_sentence_pairs() {
		assert_eq!(strip("f-r-e-e (99) here"), "(99) here");
		assert_eq!(strip("X f-r-e-e. (Next) here"), "X (Next) here");
		assert_eq!(strip("X f-r-e-e.( Next) here"), "X ( Next) here");
		assert_eq!(strip("f-r-e-e--(h)ello"), "ello");
		assert_eq!(strip("X f-r-e-e.(h)ello"), "X (h)ello");
	}

	#[aidoku_test]
	fn spelling_dots_are_not_sentence_boundaries() {
		assert_eq!(strip("X (N.o.v.e.l.i.g.h.t) (note) here"), "X here");
	}

	#[aidoku_test]
	fn a_scheme_url_keeps_the_dialogue_before_it() {
		assert_eq!(
			strip("He said \"go\" https://freweovel.com"),
			"He said \"go\""
		);
		assert_eq!(strip("Read https://freweovel.com/chapter-1."), "");
	}

	#[aidoku_test]
	fn the_pair_walk_stops_at_a_sentence_end() {
		assert_eq!(
			strip("X, f-r-e-e. (Another sentence) there was"),
			"X (Another sentence) there was"
		);
		assert_eq!(
			strip("(Previous note). f-r-e-e here"),
			"(Previous note). here"
		);
	}

	#[aidoku_test]
	fn a_site_name_takes_its_sentence() {
		assert_eq!(
			strip("The source of this content is frewebnovel.com\\."),
			""
		);
		assert_eq!(strip("See novel-fire.xyz for more."), "");
		assert_eq!(strip("The source is freweovel.co\u{271}."), "");
		assert_eq!(
			strip("He waited. The source of this content is frewebnovel.com."),
			"He waited."
		);
		assert_eq!(strip("See <<frewebnovel.com>> for more."), "");
		assert_eq!(
			strip(
				" Google search \u{1D5F3}\u{1D667}\u{1D626}\u{1D486}\u{1D464}\
				\u{1D65A}\u{1D623}\u{1D663}\u{1D630}\u{1D603}\u{212F}\u{1D459}\\. \
				\u{1D41C}\u{1D428}\u{1D45A} "
			),
			""
		);
	}

	#[aidoku_test]
	fn a_credit_glued_after_a_quote_leaves_the_dialogue() {
		assert_eq!(
			strip("\"Anyway, huh?\" freewebnovel.com"),
			"\"Anyway, huh?\""
		);
		assert_eq!(
			strip("He said \u{201C}wait.\u{201D} freewebnovel.com"),
			"He said \u{201C}wait.\u{201D}"
		);
		assert_eq!(strip("He said 'go' freewebnovel.com now."), "He said 'go'");
	}

	#[aidoku_test]
	fn a_site_takes_its_sentence_whether_a_pair_sits_beside_it() {
		assert_eq!(strip("See novel-fire.xyz (mirror) now."), "");
		assert_eq!(
			strip("He waited. The source is frewebnovel.com (mirror) now."),
			"He waited."
		);
	}

	#[aidoku_test]
	fn a_name_that_is_not_an_address_stays() {
		let capital = "the implications of the offer.His gut told him";
		assert_eq!(strip(capital), capital);
		let short = "See a.xyz for more of the story";
		assert_eq!(strip(short), short);
		let three = "See ab.cd for more of the story";
		assert_eq!(strip(three), three);
	}

	#[aidoku_test]
	fn a_pair_around_one_character_is_read_as_if_it_were_not_there() {
		assert_eq!(
			strip("The source of this content is fre(e)webnovel.com"),
			""
		);
		assert_eq!(strip("This chapter is updated by f(r)eewebn(o)vel.com"), "");
		assert_eq!(strip("New chapters on free(w)ebnovel(.)com"), "");
		assert_eq!(strip("Read at \\(f\\)re\u{1D486}web\\(n\\)ovel\\.com"), "");
	}

	#[aidoku_test]
	fn a_pair_holding_a_word_is_not_read_through() {
		let line = "The source is fre(ew)ebnovel";
		assert_eq!(strip(line), line);
		assert_eq!(
			strip("prefix.(hello) remains. Read frewebnovel.com now."),
			"prefix.(hello) remains."
		);
	}

	#[aidoku_test]
	fn prose_around_a_name_keeps_its_own_sentences() {
		assert_eq!(
			strip("Caf\u{E9} \u{201C}wait\u{2026}\u{201D} \u{2014} it\u{2019}s fine"),
			"Caf\u{E9} \u{201C}wait\u{2026}\u{201D} \u{2014} it\u{2019}s fine"
		);
	}

	#[aidoku_test]
	fn every_pair_has_two_distinct_marks() {
		for (open, close) in PAIRS {
			assert_ne!(open, close, "a pair reads one mark on both sides");
			assert_eq!(pair_close(*open), Some(*close));
		}
	}

	#[aidoku_test]
	fn the_sentence_ends_are_the_marks_that_close_one() {
		for mark in [
			'.', '!', '?', '\u{203C}', '\u{203D}', '\u{2047}', '\u{2048}', '\u{2049}',
		] {
			assert!(
				SENTENCE_ENDS.contains(&mark),
				"U+{:04X} closes a sentence",
				u32::from(mark)
			);
		}
		for mark in [
			',', ':', ';', '\u{00A1}', '\u{00BF}', '\u{2014}', '\u{2016}', '\u{2024}', '\u{2025}',
			'\u{2026}', '\u{2032}', '\u{2043}', '\u{2053}',
		] {
			assert!(
				!SENTENCE_ENDS.contains(&mark),
				"U+{:04X} can stand inside prose",
				u32::from(mark)
			);
		}
	}

	#[aidoku_test]
	fn every_quote_pair_is_read_on_the_closing_side() {
		for (open, close) in QUOTES {
			assert!(
				is_closer_quote(*close),
				"U+{:04X} closes a quote",
				u32::from(*close)
			);
			if open != close {
				assert!(
					!is_closer_quote(*open),
					"U+{:04X} only opens a quote",
					u32::from(*open)
				);
			}
		}
		let mut closers: Vec<char> = QUOTES.iter().map(|(_, close)| *close).collect();
		closers.sort_unstable();
		closers.dedup();
		assert_eq!(closers.len(), 7, "the boundary reads seven closing marks");
		assert_eq!(
			QUOTES.len(),
			10,
			"the prose blocks carry ten quotation pairs"
		);
	}
}
