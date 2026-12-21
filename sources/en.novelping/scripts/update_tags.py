import json
import os
import re
from html import unescape
from urllib.request import Request, urlopen

BASE_URL = "https://novelping.com"
# Tags on fewer series are left out, so the filter menu stays quick to load
MIN_SERIES = 25


def fetch(path: str) -> str:
	request = Request(f"{BASE_URL}{path}", headers={"User-Agent": "Mozilla/5.0"})
	with urlopen(request) as response:
		return response.read().decode("utf-8")


def slug(value: str) -> str:
	return re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-")


# The tag index drops punctuation ("Girl S Love Subplot"), so names come from the form's values
def name(value: str) -> str:
	return re.sub(r"[A-Za-z]+(?:'[A-Za-z]+)?", lambda word: word[0].capitalize(), value)


if __name__ == "__main__":
	# The tag index counts each tag's series, keyed by the slug of its link
	counts = {
		path: int(count)
		for path, count in re.findall(
			r'/tag/([^"]+)">[^<]*</a>\s*<span class="tag-index__count">(\d+)</span>',
			fetch("/tags"),
		)
	}
	# The search form's values are what the search takes
	values = dict.fromkeys(
		unescape(value)
		for value in re.findall(r'name="tags" value="([^"]*)"', fetch("/search?advanced=1"))
	)
	tags = [
		(name(value), value) for value in values if counts.get(slug(value), 0) >= MIN_SERIES
	]
	tags.sort(key=lambda tag: tag[0].lower())

	filters_json = os.path.join(
		os.path.dirname(os.path.realpath(__file__)), "..", "res", "filters.json"
	)
	with open(filters_json, "r", encoding="utf-8") as f:
		filters = json.load(f)
		for filter in filters:
			if filter.get("id") == "tags":
				filter["options"] = [name for name, _ in tags]
				filter["ids"] = [value for _, value in tags]

	with open(filters_json, "w", encoding="utf-8") as f:
		json.dump(filters, f, indent="\t", ensure_ascii=False)
		_ = f.write("\n")
