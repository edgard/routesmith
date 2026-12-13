"""Optional cultural facts from explicit OSM links via the Wikibase Action API."""

import hashlib
import re
from collections.abc import Callable
from dataclasses import replace
from datetime import date
from urllib.parse import urlsplit

from .ai import _safe
from .anchors import Anchor
from .cache import Cache
from .claims import title_key

DEFAULT = "https://www.wikidata.org/w/api.php"
_CULTURAL = {
    "bridge",
    "castle",
    "monastery",
    "fort",
    "museum",
    "attraction",
    "manor",
    "ruins",
    "monument",
    "park",
}
_DATES = {
    "P1619": "Wikidata lists {} as the official opening year.",
    "P571": "Wikidata dates its origins to {}.",
}


# Only structured, single-valued claims can appear in the text. A bridge
# crossing is a property of the bridge, never an assertion about the ride.
_RELATIONS = {
    "P177": "The bridge spans {}.",
    "P361": "Part of {}.",
    "P149": "Architectural style · {}.",
    "P1435": "Heritage designation · {}.",
}
_ID = re.compile(r"Q[1-9][0-9]{0,11}")


def _label_ok(label: object) -> bool:
    return (
        isinstance(label, str)
        and bool(re.fullmatch(r"[^\W\d_]+(?:[ '’–-][^\W\d_]+)*", label))
        and len(label) <= 64
        and _safe(label)
    )


def valid_fact(anchor: Anchor) -> bool:
    if anchor.category not in _CULTURAL or not _ID.fullmatch(anchor.wikidata):
        return False
    for template in _DATES.values():
        start, end = template.split("{}")
        year = anchor.fact.removeprefix(start).removesuffix(end)
        if re.fullmatch(r"[0-9]{4}", year) and template.format(year) == anchor.fact:
            return 1000 <= int(year) <= date.today().year
    for prop, template in _RELATIONS.items():
        start, end = template.split("{}")
        label = anchor.fact.removeprefix(start).removesuffix(end)
        if _label_ok(label) and template.format(label) == anchor.fact:
            return prop != "P177" or anchor.category == "bridge"
    return False


def endpoint(value: str) -> str:
    """Disable on 'off', unencrypted URLs, embedded credentials or query strings."""
    try:
        url = urlsplit(value)
        if (
            url.scheme == "https"
            and url.hostname
            and not (url.username or url.password or url.query or url.fragment)
        ):
            return value
    except ValueError:
        pass
    return ""


def _year(statements: list, prop: str) -> int | None:
    """Reject approximate, disputed, deprecated or qualified dates."""
    if not isinstance(statements, list):
        return None
    years = set()
    for row in statements:
        if not isinstance(row, dict):
            return None
        if row.get("rank") == "deprecated":
            continue
        try:
            snak = row["mainsnak"]
            date_value = snak["datavalue"]
            stamp = date_value["value"]
            match = re.fullmatch(r"\+([0-9]{4})-([0-9]{2})-([0-9]{2})T00:00:00Z", stamp["time"])
            if (
                not match
                or row.get("qualifiers")
                or row["rank"] not in ("normal", "preferred")
                or snak["property"] != prop
                or snak["snaktype"] != "value"
                or date_value["type"] != "time"
                or stamp["precision"] not in (9, 10, 11)
                or stamp.get("before", 0) != 0
                or stamp.get("after", 0) != 0
            ):
                return None
            year, month, day = map(int, match.groups())
            if (
                (stamp["precision"] >= 10 and not month)
                or (stamp["precision"] == 11 and not day)
                or (day and not month)
                or date(year, month or 1, day or 1) > date.today()
            ):
                return None
            years.add(year)
        except (KeyError, TypeError, ValueError):
            return None
    if len(years) != 1:
        return None
    year = years.pop()
    return year if 1000 <= year <= date.today().year else None


def _related_id(rows: object, prop: str) -> str:
    if not isinstance(rows, list) or len(rows) != 1 or not isinstance(rows[0], dict):
        return ""
    row = rows[0]
    try:
        snak = row["mainsnak"]
        data = snak["datavalue"]
        value = data["value"]
        qid = value["id"]
        if (
            row["rank"] in ("normal", "preferred")
            and not row.get("qualifiers")
            and snak["property"] == prop
            and snak["snaktype"] == "value"
            and data["type"] == "wikibase-entityid"
            and value["entity-type"] == "item"
            and _ID.fullmatch(qid)
            and value["numeric-id"] == int(qid[1:])
        ):
            return qid
    except (KeyError, TypeError, ValueError):
        pass
    return ""


def _matches(item: dict, anchor: Anchor) -> bool:
    key = title_key(anchor.name)
    if not key:
        return False
    aliases = item.get("aliases", {})
    for lang in ("pl", "en"):
        label = item["labels"].get(lang)
        other = aliases.get(lang) if isinstance(aliases, dict) else None
        for row in [label, *(other if isinstance(other, list) else [])]:
            name = row.get("value") if isinstance(row, dict) else None
            if not isinstance(name, str):
                continue
            if title_key(name) == key:
                return True
            # A directly linked Polish bridge can be disambiguated by its
            # town. Allow only an explicit locality suffix on a named bridge.
            if lang == "pl" and anchor.category == "bridge" and len(key) >= 8:
                base = re.sub(r" w [A-ZŁŚŻŹĆÓĘĄŃ][^\W\d_]+$", "", name)
                if title_key(base) == key:
                    return True
    return False


def _claim(item: dict, anchor: Anchor) -> dict:
    """The OSM name must independently agree with a Polish or English label."""
    if (
        item.get("type") != "item"
        or item.get("id") != anchor.wikidata
        or not isinstance(item.get("labels"), dict)
        or not isinstance(item.get("claims"), dict)
    ):
        return {}
    if not _matches(item, anchor):
        return {}
    for prop in _DATES:
        # Inception can be the start of works, years before a park opened.
        if prop == "P571" and anchor.category == "park":
            continue
        year = _year(item["claims"].get(prop, []), prop)
        if year:
            return {"property": prop, "year": year}
    for prop in _RELATIONS:
        if prop == "P177" and anchor.category != "bridge":
            continue
        target = _related_id(item["claims"].get(prop), prop)
        if target and target != anchor.wikidata:
            return {"property": prop, "target": target}
    return {}


def _entities(fetch: Callable, ids: set[str], props: str) -> dict:
    response = fetch(
        {
            "action": "wbgetentities",
            "ids": "|".join(sorted(ids)),
            "props": props,
            "languages": "pl|en",
            "format": "json",
            "maxlag": "5",
        }
    )
    if (
        not isinstance(response, dict)
        or "error" in response
        or response.get("success") != 1
        or not isinstance(response.get("entities"), dict)
    ):
        raise RuntimeError("Incomplete Wikidata response")
    return response["entities"]


def enrich(
    anchors: list[Anchor],
    cache: Cache,
    url: str,
    fetch: Callable[[dict[str, str]], object] | None,
) -> tuple[list[Anchor], int]:
    """Batch direct claims, then resolve only referenced public labels. No labels, coordinates or route identifiers leave."""
    if not url:
        return anchors, 0
    pending: dict[Anchor, str] = {}
    facts: dict[Anchor, dict] = {}
    for a in anchors:
        if a.category not in _CULTURAL or not re.fullmatch(r"Q[1-9][0-9]{0,11}", a.wikidata):
            continue
        identity = "\n".join((url, a.wikidata, a.category, title_key(a.name)))
        key = "wikidata-v2:" + hashlib.sha256(identity.encode()).hexdigest()
        cached = cache.get_geo(key)
        if isinstance(cached, dict):
            facts[a] = cached
        else:
            pending[a] = key
    hits = len(facts)
    if pending and fetch is not None:
        entities = _entities(fetch, {a.wikidata for a in pending}, "labels|aliases|claims")
        for a, key in pending.items():
            item = entities.get(a.wikidata)
            if isinstance(item, dict) and item.get("id") == a.wikidata:
                facts[a] = _claim(item, a)
                cache.put_geo(key, facts[a])

    labels = {}
    missing = {}
    for claim in facts.values():
        ref = claim.get("target")
        if not isinstance(ref, str) or not _ID.fullmatch(ref):
            continue
        key = "wikidata-label:" + hashlib.sha256(f"{url}/{ref}".encode()).hexdigest()
        cached = cache.get_geo(key)
        if isinstance(cached, dict):
            labels[ref] = cached
        else:
            missing[ref] = key
    if missing and fetch is not None:
        entities = _entities(fetch, set(missing), "labels")
        for ref, key in missing.items():
            node = entities.get(ref)
            if not isinstance(node, dict) or node.get("type") != "item" or node.get("id") != ref:
                continue
            names = node.get("labels")
            if not isinstance(names, dict):
                continue
            labels[ref] = {
                lang: row["value"]
                for lang, row in names.items()
                if lang in ("pl", "en") and isinstance(row, dict) and _label_ok(row.get("value"))
            }
            cache.put_geo(key, labels[ref])
    results = []
    for a in anchors:
        record = facts.get(a, {})
        prop, year = record.get("property"), record.get("year")
        if (
            isinstance(prop, str)
            and prop in _DATES
            and type(year) is int
            and 1000 <= year <= date.today().year
        ):
            a = replace(a, fact=_DATES[prop].format(year))
        elif isinstance(prop, str) and prop in _RELATIONS and isinstance(record.get("target"), str):
            names = labels.get(record["target"], {})
            label = names.get("pl") if prop in ("P177", "P361") else None
            label = label or names.get("en")
            if _label_ok(label):
                a = replace(a, fact=_RELATIONS[prop].format(label))
        results.append(a)
    return results, hits
