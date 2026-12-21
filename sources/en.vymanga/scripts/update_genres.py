import json
import os
import re
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from html.parser import HTMLParser

BASE_URL = "https://mangavyvy.com"
ACRONYMS = {"ai", "bdsm", "bl", "gl", "ml", "ntr", "oel", "sm"}


class GenreHTMLParser(HTMLParser):
	def __init__(self):
		super().__init__()
		self.genres = []
		self.current_id = None
		self.current_name = ""

	def handle_starttag(self, tag, attrs):
		attrs = dict(attrs)
		if tag == "span" and "checkbox-genre" in attrs.get("class", ""):
			self.current_id = attrs.get("data-value")

	def handle_endtag(self, tag):
		if tag == "span" and self.current_id is not None:
			self.genres.append((" ".join(self.current_name.split()), self.current_id))
			self.current_id = None
			self.current_name = ""

	def handle_data(self, data):
		if self.current_id is not None:
			self.current_name += data


def fetch(path):
	request = urllib.request.Request(BASE_URL + path, headers={"User-Agent": "Mozilla/5.0"})
	with urllib.request.urlopen(request, timeout=60) as response:
		return response.read().decode("utf-8")


# Names the site gives all in lowercase or all in capitals are title cased
def title(name):
	if name == name.lower():
		return re.sub(r"[^ /(]+", lambda word: word[0][:1].upper() + word[0][1:], name)
	if name != name.upper():
		return name[:1].upper() + name[1:]
	return re.sub(
		r"[^\W\d_]+",
		lambda word: word[0].upper() if word[0].lower() in ACRONYMS else word[0].capitalize(),
		name,
	)


# A genre id is "<name>-<number>-<slug>", and the search matches the slug
def has_series(genre_id):
	query = urllib.parse.urlencode([("has_chapter", "0"), ("genre[]", genre_id)])
	return 'class="comic-card' in fetch(f"/search?{query}")


def fetch_genres():
	parser = GenreHTMLParser()
	parser.feed(fetch("/search"))
	genres = {}
	for name, genre_id in parser.genres:
		genres.setdefault(genre_id.rsplit("-", 1)[1], (title(name), genre_id))
	with ThreadPoolExecutor(4) as pool:
		listed = list(pool.map(has_series, [genre_id for _, genre_id in genres.values()]))
	return sorted(
		(genre for genre, found in zip(genres.values(), listed) if found),
		key=lambda genre: genre[0].lower(),
	)


def update(path, update_file):
	with open(path, "r", encoding="utf-8") as f:
		data = json.load(f)
	update_file(data)
	with open(path, "w", encoding="utf-8") as f:
		json.dump(data, f, indent="\t", ensure_ascii=False)
		f.write("\n")


if __name__ == "__main__":
	genres = fetch_genres()
	names = [name for name, _ in genres]
	ids = [genre_id for _, genre_id in genres]
	res = os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "res")

	def update_filters(filters):
		for filter in filters:
			if filter.get("id") == "genre":
				filter["options"] = names
				filter["ids"] = ids

	def update_settings(settings):
		for group in settings:
			for item in group.get("items", []):
				if item.get("key") == "excludedGenres":
					item["values"] = ids
					item["titles"] = names

	update(os.path.join(res, "filters.json"), update_filters)
	update(os.path.join(res, "settings.json"), update_settings)
	print(f"Updated {len(genres)} genres.")
