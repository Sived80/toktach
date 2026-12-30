"""Validate the provider catalog (catalog/*.json).

Standard library only. Used by tools/gate.py and tests/test_catalog.py.
The catalog is data, not code: one JSON file per AI, extensible by dropping a
new file in catalog/ (or catalog/user/ for user overrides, not checked here).
Unknown extra keys are tolerated on purpose (forward compatibility).

Each rule is a small function; the policy rules are a table of (predicate, message) pairs.
"""
import json
import re
import sys
from datetime import date
from pathlib import Path

SCHEMA_VERSION = 1
EFFORTS = ("A", "B", "C", "D", "E")
LEVELS = ("L1", "L2", "L3")
PROVENANCE = ("measured", "estimated", "absent")
TERMS_RISK = ("none", "low", "medium", "high", "unknown")
CONFIDENCE = ("high", "medium", "low", "unverified")
ROUTE_STATUS = ("first_round", "later", "excluded")
AUTH = ("none", "api_key", "admin_key", "session", "oauth")
FIRST_ROUND = ("claude", "antigravity", "copilot", "ollama", "openrouter")
LOOPBACK = ("127.0.0.1", "localhost")

ID_RE = re.compile(r"^[a-z][a-z0-9-]*$")
ENV_RE = re.compile(r"^[A-Z][A-Z0-9_]*$")
HOST_RE = re.compile(r"^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$")
FORBIDDEN_ROUTE_KEYS = ("sources", "observed_in_third_party_code", "third_party_observation")
ENDPOINT_RE = re.compile(r"^(GET|POST) /\S*$")
SECRET_RE = re.compile(
    r"(sk-[A-Za-z0-9_-]{16,}|sk-ant-[A-Za-z0-9_-]{8,}|eyJ[A-Za-z0-9_-]{20,}"
    r"|AIza[0-9A-Za-z_-]{20,}|Bearer\s+[A-Za-z0-9._-]{20,})"
)
IMPERSONATION_RE = re.compile(r"claude-code/\d|codex-cli|Mozilla/5\.0", re.IGNORECASE)
ENTRY_KEYS = ("schema_version", "id", "name", "common_use_rank", "category", "detect", "routes")
DETECT_KEYS = ("executables", "paths", "env_names", "local_ports", "processes")
PROCESS_RE = re.compile(r"[a-z0-9][a-z0-9 ._-]*")
ROUTE_KEYS = (
    "id", "source_level", "effort", "auth", "official", "consent_required", "terms_risk",
    "provenance", "status", "hosts", "endpoints", "measures", "verified_at",
    "confidence", "notes",
)
ENUM_FIELDS = (
    ("source_level", LEVELS), ("effort", EFFORTS), ("auth", AUTH), ("provenance", PROVENANCE),
    ("terms_risk", TERMS_RISK), ("confidence", CONFIDENCE), ("status", ROUTE_STATUS),
)


def _is_iso_date(value):
    try:
        date.fromisoformat(value)
    except (TypeError, ValueError):
        return False
    return True


# ---------------------------------------------------------------- detect block

def _detect_value_errors(where, detect):
    errors = [f"{where}: bad environment variable name {n!r}"
              for n in detect.get("env_names", []) if not ENV_RE.match(str(n))]
    errors += [f"{where}: bad port {p!r}"
               for p in detect.get("local_ports", []) if not isinstance(p, int) or not 0 < p < 65536]
    errors += [f"{where}: bad process name {n!r}"
               for n in detect.get("processes", []) if not PROCESS_RE.fullmatch(str(n))]
    return errors


def _detect_errors(entry_id, detect):
    where = f"{entry_id}.detect"
    if not isinstance(detect, dict):
        return [f"{where}: must be an object"]
    errors = [f"{where}: missing list {key}" for key in DETECT_KEYS if not isinstance(detect.get(key), list)]
    return errors + _detect_value_errors(where, detect)


# ---------------------------------------------------------------- route: shape

def _key_errors(where, route):
    errors = [f"{where}: {key} is not allowed (the catalog keeps no source trail)"
              for key in FORBIDDEN_ROUTE_KEYS if key in route]
    return errors + [f"{where}: missing key {key}" for key in ROUTE_KEYS if key not in route]


def _id_errors(entry_id, where, route):
    if ID_RE.match(route["id"]) and route["id"].startswith(entry_id + "-"):
        return []
    return [f"{where}: route id must be kebab-case and start with '{entry_id}-'"]


def _enumeration_errors(where, route):
    return [f"{where}: {key} must be one of {allowed}, got {route[key]!r}"
            for key, allowed in ENUM_FIELDS if route[key] not in allowed]


def _type_errors(where, route):
    errors = [f"{where}: {key} must be true or false"
              for key in ("official", "consent_required") if not isinstance(route[key], bool)]
    if not _is_iso_date(route["verified_at"]):
        errors.append(f"{where}: verified_at must be an ISO date")
    return errors


def _host_problem(host):
    if not isinstance(host, str) or not HOST_RE.match(host):
        return f"host must be a bare hostname, got {host!r}"
    if host.replace(".", "").isdigit() and host not in LOOPBACK:
        return f"IP hosts other than loopback are not allowed, got {host!r}"
    return None


def _endpoint_problem(endpoint):
    if not isinstance(endpoint, str) or not ENDPOINT_RE.match(endpoint):
        return f"bad endpoint {endpoint!r}"
    return None


def _host_errors(where, route):
    problems = [_host_problem(host) for host in route.get("hosts", [])]
    problems += [_endpoint_problem(endpoint) for endpoint in route.get("endpoints", [])]
    return [f"{where}: {problem}" for problem in problems if problem]


# ---------------------------------------------------------------- route: policy table

def _l3_without_consent(route):
    return route.get("source_level") == "L3" and route.get("consent_required") is not True


def _l3_claims_no_risk(route):
    return route.get("source_level") == "L3" and route.get("terms_risk") == "none"


def _effort_a_needs_something(route):
    return route.get("effort") == "A" and (route.get("consent_required") is not False or route.get("auth") != "none")


def _effort_a_leaves_machine(route):
    return route.get("effort") == "A" and any(h not in LOOPBACK for h in route.get("hosts", []))


def _effort_c_not_plain_key(route):
    return route.get("effort") == "C" and route.get("auth") != "api_key"


def _l1_wrong_auth(route):
    return route.get("source_level") == "L1" and route.get("auth") not in ("api_key", "admin_key")


def _l1_measured_not_official(route):
    return (route.get("source_level") == "L1" and route.get("provenance") == "measured"
            and route.get("official") is not True)


def _first_round_without_hosts(route):
    network = route.get("source_level") in ("L1", "L3")
    return route.get("status") == "first_round" and network and not route.get("hosts", [])


def _measures_missing(route):
    return route.get("provenance") != "absent" and not route.get("measures")


def _excluded_without_reason(route):
    return route.get("status") == "excluded" and not str(route.get("notes", "")).strip()


POLICY_RULES = (
    (_l3_without_consent, "L3 routes must require consent"),
    (_l3_claims_no_risk, "L3 routes cannot declare terms_risk none"),
    (_effort_a_needs_something, "effort A means no consent and no auth"),
    (_effort_a_leaves_machine, "effort A routes must stay on this machine"),
    (_effort_c_not_plain_key, "effort C means a plain API key"),
    (_l1_wrong_auth, "L1 routes use an API key or an admin key"),
    (_l1_measured_not_official, "measured L1 data must come from an official API"),
    (_first_round_without_hosts, "first-round network routes must list their hosts"),
    (_measures_missing, "measures cannot be empty unless provenance is absent"),
    (_excluded_without_reason, "excluded routes must explain why in notes"),
)


def _policy_errors(where, route):
    """Cross-field rules: what each source level and effort tier may do."""
    return [f"{where}: {message}" for broken, message in POLICY_RULES if broken(route)]


def check_route(entry_id, route):
    where = f"{entry_id}/{route.get('id', '?')}"
    errors = _key_errors(where, route)
    if errors:
        return errors
    errors = _id_errors(entry_id, where, route) + _enumeration_errors(where, route)
    errors += _type_errors(where, route) + _host_errors(where, route)
    return errors or _policy_errors(where, route)


# ---------------------------------------------------------------- entry

def _entry_field_errors(entry_id, entry):
    errors = []
    if entry["schema_version"] != SCHEMA_VERSION:
        errors.append(f"{entry_id}: schema_version must be {SCHEMA_VERSION}")
    if not ID_RE.match(str(entry["id"])):
        errors.append(f"{entry_id}: id must be kebab-case")
    if not str(entry["name"]).strip():
        errors.append(f"{entry_id}: name is empty")
    if not isinstance(entry["common_use_rank"], int) or entry["common_use_rank"] < 1:
        errors.append(f"{entry_id}: common_use_rank must be a positive integer")
    return errors


def _routes_errors(entry_id, routes):
    if not isinstance(routes, list) or not routes:
        return [f"{entry_id}: routes must be a non-empty list"]
    errors, seen = [], set()
    for route in routes:
        errors += check_route(entry_id, route)
        if route.get("id") in seen:
            errors.append(f"{entry_id}: duplicate route id {route.get('id')}")
        seen.add(route.get("id"))
    return errors


def check_entry(entry):
    if not isinstance(entry, dict):
        return ["entry must be an object"]
    entry_id = entry.get("id", "?")
    errors = [f"{entry_id}: missing key {key}" for key in ENTRY_KEYS if key not in entry]
    if errors:
        return errors
    errors = _entry_field_errors(entry_id, entry) + _detect_errors(entry_id, entry["detect"])
    return errors + _routes_errors(entry_id, entry["routes"])


# ---------------------------------------------------------------- text and catalog level

def check_text(name, text):
    """Raw-text rules: no secrets, no client impersonation anywhere in the file."""
    errors = []
    if SECRET_RE.search(text):
        errors.append(f"{name}: something that looks like a secret was found")
    if IMPERSONATION_RE.search(text):
        errors.append(f"{name}: client impersonation strings are not allowed")
    if re.search(r'"user_agent"', text, re.IGNORECASE):
        errors.append(f"{name}: a user_agent key is not allowed (we use our own)")
    return errors


def _duplicate_errors(label, values):
    repeated = sorted({v for v in values if values.count(v) > 1}, key=str)
    return [f"duplicate {label} {value}" for value in repeated]


def _first_round_routes(entry):
    return [r for r in entry.get("routes", []) if r.get("status") == "first_round"]


def _first_round_scope_errors(entries):
    return [f"{e.get('id')}: first_round routes only allowed for {FIRST_ROUND}"
            for e in entries if _first_round_routes(e) and e.get("id") not in FIRST_ROUND]


def _first_round_presence_errors(entries):
    present = {e.get("id"): e for e in entries}
    errors = []
    for wanted in FIRST_ROUND:
        entry = present.get(wanted)
        if entry is None:
            errors.append(f"first-round provider {wanted} is missing from the catalog")
        elif not _first_round_routes(entry):
            errors.append(f"{wanted}: needs at least one first_round route")
    return errors


def check_catalog_entries(entries):
    """Rules across the whole catalog: unique ids and ranks, first-round scope."""
    errors = _duplicate_errors("provider id", [e.get("id") for e in entries])
    errors += _duplicate_errors("common_use_rank", [e.get("common_use_rank") for e in entries])
    return errors + _first_round_scope_errors(entries) + _first_round_presence_errors(entries)


def _load_file(path):
    """Return (entry or None, errors) for one catalog file."""
    text = path.read_text(encoding="utf-8")
    errors = check_text(path.name, text)
    try:
        entry = json.loads(text)
    except json.JSONDecodeError as exc:
        return None, errors + [f"{path.name}: invalid JSON ({exc})"]
    return entry, errors + check_entry(entry)


def load_catalog(directory):
    """Return (entries, errors) for every catalog/*.json except files starting with '_'."""
    entries, errors = [], []
    for path in sorted(Path(directory).glob("*.json")):
        if path.name.startswith("_"):
            continue
        entry, file_errors = _load_file(path)
        errors += file_errors
        if entry is not None:
            entries.append(entry)
    return entries, errors + check_catalog_entries(entries)


def main(argv):
    directory = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parent.parent / "catalog"
    entries, errors = load_catalog(directory)
    for line in errors:
        print("ERROR", line)
    print(f"{len(entries)} providers, {len(errors)} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
