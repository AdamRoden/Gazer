# Rebuild resources/predict/word-ranks.txt.
#
# Frequencies come from wordfreq's English large list (CC BY-SA 4.0):
# Wikipedia, OpenSubtitles, SUBTLEX, Google Books Ngrams, Leeds Internet Corpus,
# and ParaCrawl, combined by Robyn Speer. A word is kept when its Zipf frequency
# is at least 2.5 (about once per 3 million words).
#
# Proper names are added from US public-domain lists and GeoNames (CC BY 4.0),
# and the third column is 1 so the Speak chips capitalize them. A name already
# in wordfreq keeps that count. A name wordfreq does not list gets a small
# count so it can still complete, without outranking words people actually say.
#
# Usage:
#   python tools/build-word-ranks.py
# Then rebuild the model:
#   build\BuildPredictModel.exe resources\predict\starter-sentences.txt resources\predict\word-ranks.txt resources\predict\model.bin

import csv
import gzip
import io
import math
import sys
import urllib.request
import zipfile
from pathlib import Path

import msgpack

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "resources" / "predict" / "word-ranks.txt"
CACHE = Path.home() / "AppData" / "Local" / "Temp" / "gazer-lexicon"
ZIPF_MIN = 2.5
COUNT_SCALE = 20_000_000
SSA_MIN = 2000
SURNAME_MIN = 10000
CITY_MIN = 200_000
MAX_ROWS = 90000

WORDFREQ_URL = "https://raw.githubusercontent.com/rspeer/wordfreq/v3.0.2/wordfreq/data/large_en.msgpack.gz"
# ssa.gov returns 403 to this builder. This is the same national names.zip the SSA publishes.
SSA_URL = "https://github.com/hackerb9/ssa-baby-names/raw/main/raw-data/names.zip"
# census.gov rejects this builder. FiveThirtyEight republishes the 2010 surname file.
CENSUS_URL = "https://raw.githubusercontent.com/fivethirtyeight/data/master/most-common-name/surnames.csv"
COUNTRY_URL = "https://download.geonames.org/export/dump/countryInfo.txt"
CITIES_URL = "https://download.geonames.org/export/dump/cities15000.zip"

# Ordinary words that are also names or places. They stay lowercase mid-sentence.
# Closed-class words are not listed here. PredictTrain refuses to mark those proper.
DENY = {
    "al", "angel", "art", "autumn", "baker", "bank", "bath", "bear", "bell",
    "berry", "bill", "bird", "bishop", "black", "bo", "bridge", "brook", "brown", "candy",
    "carter", "center", "centre", "chance", "chase", "cherry", "church", "city", "cliff",
    "colonel", "cook", "cooper", "count", "crystal", "dale", "dawn", "de", "del", "des",
    "di", "don", "drew", "duke", "earl", "east", "fall", "faith", "field", "fish", "forest",
    "fort", "fox", "general", "ginger", "glen", "gold", "grace", "gray", "green",
    "grey", "hall", "heaven", "hill", "hope", "hunter", "independence", "island", "ivory",
    "jade", "jo", "joy", "king", "knight", "la", "lady", "lake", "lane", "las",
    "le", "long", "lord", "los", "major", "man", "march", "mark", "marsh",
    "may", "mobile", "moon", "mountain", "new", "nice", "normal", "north", "orange",
    "page", "park", "pat", "pearl", "penny", "pope", "port", "price", "prince", "rain",
    "ray", "reading", "reed", "rich", "river", "robin", "rock", "rocky", "rose", "ruby",
    "san", "silver", "sky", "snow", "south", "spring", "st", "star", "stone", "storm",
    "street", "summer", "sunny", "surprise", "temple", "town", "turkey", "turner", "van",
    "von", "ward", "wells", "west", "white", "will", "winter", "wolf", "wood", "woody",
    "young", "best", "call", "case", "day", "early", "ever", "good", "guy", "hand",
    "head", "high", "house", "job", "law", "little", "love", "means", "oh", "person",
    "post", "power", "read", "said", "small", "still", "story", "way", "true", "baby",
    "worth", "blue", "key", "seven", "daily", "ball", "box", "card", "wall", "cross",
    "miles", "fair", "link", "quick", "sell", "justice", "sun", "author", "judge",
    "battle", "brain", "hurt", "stock", "beach", "cash", "dream", "sweet", "gay",
    "laws", "block", "queen", "glass", "royal", "brand", "smart", "ring", "camp",
    "lucky", "driver", "unique", "edge", "tea", "victory", "promise", "crew", "dick",
    "ocean", "powers", "banks", "brothers", "honor", "younger", "era", "golden",
    "pool", "urban", "flowers", "lay", "strange", "minor", "tiny", "walls", "bright",
    "desire", "wing", "fields", "branch", "bunch", "navy", "parent", "rice",
    "princess", "sample", "unknown", "singer", "wise", "hunt", "junior", "marks",
    "rush", "sharp", "bone", "cloud", "hills", "castle", "charity", "gross", "waters",
    "woods", "legend", "passion", "diamond", "kit", "root", "saint", "pack",
    "journey", "kitchen", "bond",
}

STATES = {
    "alabama", "alaska", "arizona", "arkansas", "california", "colorado", "connecticut",
    "delaware", "florida", "georgia", "hawaii", "idaho", "illinois", "indiana", "iowa",
    "kansas", "kentucky", "louisiana", "maine", "maryland", "massachusetts", "michigan",
    "minnesota", "mississippi", "missouri", "montana", "nebraska", "nevada", "ohio",
    "oklahoma", "oregon", "pennsylvania", "tennessee", "texas", "utah", "vermont",
    "washington", "wisconsin", "wyoming", "carolina", "dakota", "hampshire", "jersey",
    "mexico", "rhode", "virginia", "york",
}

MONTHS = {
    "january", "february", "april", "june", "july", "august", "september", "october",
    "november", "december",
}

REGIONS = {"america", "africa", "europe", "asia", "britain", "england", "scotland", "ireland", "wales"}

WEEKDAYS = {"monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"}

DEMONYMS = {
    "french", "german", "spanish", "italian", "chinese", "japanese", "russian",
    "english", "irish", "british", "american", "mexican", "canadian", "african",
    "european", "asian", "indian", "korean", "greek", "roman", "latin", "arabic",
    "hebrew", "polish", "swedish", "dutch", "portuguese", "brazilian", "egyptian",
    "turkish", "jewish", "catholic", "christian", "muslim", "scottish", "australian",
}

# Common place names the Zipf cutoff would otherwise leave lowercase.
ALWAYS_PLACES = {"australia", "china", "france", "india", "london", "paris", "rome"}

# These capitalize even when the word is also an ordinary word. May and March stay out:
# one is a modal and the other is a verb.
ALWAYS = MONTHS | WEEKDAYS | DEMONYMS | STATES | REGIONS | ALWAYS_PLACES
DENY -= ALWAYS


def fetch(url: str, dest: Path) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists() and dest.stat().st_size > 0:
        return dest
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"},
    )
    print(f"download {url}", file=sys.stderr)
    with urllib.request.urlopen(req, timeout=180) as response, dest.open("wb") as out:
        out.write(response.read())
    return dest


def shape_ok(word: str) -> bool:
    if not (2 <= len(word) <= 24):
        return False
    if not word[0].isascii() or not word[-1].isascii():
        return False
    if not ("a" <= word[0] <= "z") or not ("a" <= word[-1] <= "z"):
        return False
    for ch in word:
        if not (("a" <= ch <= "z") or ch in "'-"):
            return False
    return True


def freq_to_count(freq: float) -> int:
    return max(1, int(round(freq * COUNT_SCALE)))


def synthetic(n: int, cap: int) -> int:
    if n <= 0:
        return 2
    return max(2, min(cap, int(round(n / 20000))))


def load_wordfreq(path: Path) -> dict[str, float]:
    with gzip.open(path, "rb") as infile:
        data = msgpack.unpackb(infile.read(), raw=False)
    header = data[0]
    if header.get("format") != "cB" or header.get("version") != 1:
        raise SystemExit(f"unexpected wordfreq header: {header}")
    freqs: dict[str, float] = {}
    for index, bucket in enumerate(data[1:]):
        freq = 10 ** (-index / 100)
        for word in bucket:
            if isinstance(word, str):
                freqs[word.lower()] = freq
    return freqs


def load_ssa(path: Path) -> dict[str, int]:
    totals: dict[str, int] = {}
    with zipfile.ZipFile(path) as zf:
        for name in zf.namelist():
            if not name.lower().endswith(".txt"):
                continue
            with zf.open(name) as raw:
                text = io.TextIOWrapper(raw, encoding="utf-8", errors="replace")
                for line in text:
                    parts = line.strip().split(",")
                    if len(parts) < 3:
                        continue
                    word = parts[0].lower()
                    try:
                        count = int(parts[2])
                    except ValueError:
                        continue
                    totals[word] = totals.get(word, 0) + count
    return totals


def load_surnames(path: Path) -> dict[str, int]:
    totals: dict[str, int] = {}

    def consume(text: io.TextIOBase) -> None:
        reader = csv.DictReader(text)
        fields = reader.fieldnames or []
        name_key = next(k for k in fields if k and k.lower() == "name")
        count_key = next(k for k in fields if k and k.lower() == "count")
        for row in reader:
            word = (row.get(name_key) or "").strip().lower()
            try:
                count = int(float(row.get(count_key) or "0"))
            except ValueError:
                continue
            if word:
                totals[word] = max(totals.get(word, 0), count)

    if zipfile.is_zipfile(path):
        with zipfile.ZipFile(path) as zf:
            csv_name = next(n for n in zf.namelist() if n.lower().endswith(".csv"))
            with zf.open(csv_name) as raw:
                consume(io.TextIOWrapper(raw, encoding="utf-8", errors="replace"))
    else:
        with path.open(encoding="utf-8", errors="replace") as handle:
            consume(handle)
    return totals


def load_places(country_path: Path, cities_path: Path) -> dict[str, int]:
    places: dict[str, int] = {}

    def add(word: str, weight: int) -> None:
        word = word.strip().lower()
        if not shape_ok(word):
            return
        places[word] = max(places.get(word, 0), weight)

    for word in STATES | REGIONS | MONTHS:
        add(word, 400_000)
    with country_path.open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            if not line or line.startswith("#"):
                continue
            parts = line.rstrip("\n").split("\t")
            if len(parts) < 6:
                continue
            add(parts[4], 500_000)
            add(parts[5], 200_000)
    with zipfile.ZipFile(cities_path) as zf:
        city_name = next(n for n in zf.namelist() if n.lower().endswith(".txt"))
        with zf.open(city_name) as raw:
            text = io.TextIOWrapper(raw, encoding="utf-8", errors="replace")
            for line in text:
                parts = line.rstrip("\n").split("\t")
                if len(parts) < 15 or parts[6] != "P":
                    continue
                try:
                    pop = int(parts[14] or "0")
                except ValueError:
                    continue
                if pop < CITY_MIN:
                    continue
                add(parts[2], pop)
    return places


def main() -> None:
    CACHE.mkdir(parents=True, exist_ok=True)
    freqs = load_wordfreq(fetch(WORDFREQ_URL, CACHE / "large_en.msgpack.gz"))
    given = load_ssa(fetch(SSA_URL, CACHE / "ssa-names.zip"))
    surnames = load_surnames(fetch(CENSUS_URL, CACHE / "surnames.csv"))
    places = load_places(
        fetch(COUNTRY_URL, CACHE / "countryInfo.txt"),
        fetch(CITIES_URL, CACHE / "cities15000.zip"),
    )

    given_keep = {w for w, n in given.items() if n >= SSA_MIN and shape_ok(w)}
    surname_keep = {w for w, n in surnames.items() if n >= SURNAME_MIN and shape_ok(w)}
    place_keep = {w for w in places if shape_ok(w)}

    words: dict[str, int] = {}
    for word, freq in freqs.items():
        if not shape_ok(word):
            continue
        zipf = math.log10(freq) + 9 if freq > 0 else 0
        if zipf < ZIPF_MIN and word not in given_keep and word not in surname_keep and word not in place_keep:
            continue
        words[word] = freq_to_count(freq)

    def ensure(word: str, count: int) -> None:
        if not shape_ok(word):
            return
        if word not in words:
            words[word] = count

    for word in given_keep:
        ensure(word, synthetic(given[word], 40))
    for word in surname_keep:
        ensure(word, synthetic(surnames[word], 40))
    for word in place_keep:
        ensure(word, synthetic(places[word], 30))

    ranked = sorted(words.items(), key=lambda kv: (-kv[1], kv[0]))
    if len(ranked) > MAX_ROWS:
        ranked = ranked[:MAX_ROWS]
    kept = {w for w, _ in ranked}

    def zipf_of(word: str) -> float:
        freq = freqs.get(word, 0.0)
        if freq <= 0:
            return 0.0
        return math.log10(freq) + 9

    def is_proper(word: str) -> bool:
        # Two-letter tokens are pronouns, surnames, and abbreviations.
        if len(word) < 3 or word in DENY:
            return False
        if word in ALWAYS:
            return True
        # Given names stay proper even when people say them often. John is near 5.4.
        # Surnames and cities that are ordinary words stay lowercase.
        zipf = zipf_of(word)
        if word in given_keep and zipf < 6.2:
            return True
        if word in surname_keep and zipf < 5.15:
            return True
        return word in place_keep and zipf < 4.5

    proper_n = 0
    lines = [
        "# Usage counts for word completion and spelling. Third column is 1 when the chip capitalizes the word.",
        "# Frequencies: wordfreq English large (Zipf >= 2.5), CC BY-SA 4.0.",
        "# https://github.com/rspeer/wordfreq  Combined from Wikipedia, OpenSubtitles 2018,",
        "# SUBTLEX (Brysbaert et al.), Google Books Ngrams, the Leeds Internet Corpus, and ParaCrawl.",
        "# Names: US Social Security baby names and 2010 Census surnames (US public domain),",
        "# plus countries, states, and cities from GeoNames (CC BY 4.0, https://www.geonames.org/).",
        "# A name already counted by wordfreq keeps that count. Other names use a small count.",
        "# word<tab>count<tab>proper",
    ]
    top_proper = []
    for word, count in ranked:
        flag = 1 if is_proper(word) else 0
        if flag:
            proper_n += 1
            if len(top_proper) < 30:
                top_proper.append(word)
        lines.append(f"{word}\t{count}\t{flag}")
    expect = {
        "the": 0, "don't": 0, "i'm": 0, "mom": 0, "favourite": 0, "favorite": 0,
        "color": 0, "colour": 0, "nauseous": 0, "diaper": 0, "thirsty": 0,
        "toothbrush": 0, "wheelchair": 0, "oops": 0, "sorta": 0, "pajamas": 0,
        "keyboard": 0, "nice": 0, "may": 0, "mark": 0, "hurt": 0, "google": 0,
        "john": 1, "smith": 1, "maria": 1, "washington": 1, "china": 1,
        "london": 1, "paris": 1, "june": 1, "sippy": None,
    }
    for word, flag in expect.items():
        if flag is None:
            if word in kept:
                raise SystemExit(f"{word} should be absent")
            continue
        if word not in kept or int(is_proper(word)) != flag:
            raise SystemExit(f"{word}: expected proper={flag}")
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"wrote {OUT}")
    print(f"rows={len(ranked)} proper={proper_n} wordfreq={len(freqs)} given={len(given_keep)} surnames={len(surname_keep)} places={len(place_keep)}")
    print("top proper:", ", ".join(top_proper))


if __name__ == "__main__":
    main()
