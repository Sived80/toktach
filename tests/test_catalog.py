"""Tests for the catalog validator and for the real catalog (written before the entries)."""
import copy
import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import check_catalog as cc  # noqa: E402


def good_route(**overrides):
    route = {
        "id": "demo-key",
        "source_level": "L1",
        "effort": "C",
        "auth": "api_key",
        "official": True,
        "consent_required": False,
        "terms_risk": "none",
        "provenance": "measured",
        "status": "later",
        "hosts": ["api.example.com"],
        "endpoints": ["GET /v1/balance"],
        "measures": ["balance"],
        "verified_at": "2026-10-22",
        "confidence": "medium",
        "notes": "",
    }
    route.update(overrides)
    return route


def good_entry(**overrides):
    entry = {
        "schema_version": 1,
        "id": "demo",
        "name": "Demo AI",
        "common_use_rank": 99,
        "category": "api",
        "detect": {"executables": [], "paths": [], "env_names": ["DEMO_API_KEY"], "local_ports": [], "processes": []},
        "routes": [good_route()],
    }
    entry.update(overrides)
    return entry


def errors_for_route(**overrides):
    return cc.check_entry(good_entry(routes=[good_route(**overrides)]))


class ValidatorRules(unittest.TestCase):
    def assertRejected(self, errors, fragment):
        self.assertTrue(any(fragment in e for e in errors), f"{fragment!r} not in {errors}")

    def test_good_entry_passes(self):
        self.assertEqual(cc.check_entry(good_entry()), [])

    def test_missing_entry_keys_are_reported(self):
        for key in cc.ENTRY_KEYS:
            entry = good_entry()
            del entry[key]
            self.assertRejected(cc.check_entry(entry), f"missing key {key}")

    def test_missing_route_keys_are_reported(self):
        for key in cc.ROUTE_KEYS:
            route = good_route()
            del route[key]
            self.assertRejected(cc.check_entry(good_entry(routes=[route])), f"missing key {key}")

    def test_enumerations_are_enforced(self):
        for key, bad in (("effort", "Z"), ("source_level", "L9"), ("provenance", "guess"),
                         ("terms_risk", "scary"), ("confidence", "sure"), ("status", "soon"),
                         ("auth", "password")):
            self.assertRejected(errors_for_route(**{key: bad}), key)

    def test_l3_requires_consent_and_declared_risk(self):
        l3 = dict(source_level="L3", effort="B", auth="session", official=False)
        self.assertRejected(errors_for_route(consent_required=False, terms_risk="high", **l3), "must require consent")
        self.assertRejected(errors_for_route(consent_required=True, terms_risk="none", **l3), "terms_risk none")
        self.assertEqual(errors_for_route(consent_required=True, terms_risk="high", **l3), [])

    def test_effort_a_must_stay_local_and_need_nothing(self):
        local = dict(source_level="L2", effort="A", auth="none", official=False, provenance="estimated")
        self.assertEqual(errors_for_route(hosts=[], endpoints=[], **local), [])
        self.assertEqual(errors_for_route(hosts=["127.0.0.1"], **local), [])
        self.assertRejected(errors_for_route(hosts=["api.example.com"], **local), "stay on this machine")
        self.assertRejected(errors_for_route(hosts=[], consent_required=True, **local), "no consent and no auth")

    def test_effort_c_means_api_key(self):
        self.assertRejected(errors_for_route(effort="C", auth="admin_key"), "plain API key")

    def test_l1_measured_data_must_be_official(self):
        self.assertRejected(errors_for_route(official=False), "official API")

    def test_route_id_must_start_with_provider_id(self):
        self.assertRejected(errors_for_route(id="other-key"), "must be kebab-case and start with")

    def test_source_trail_fields_are_forbidden(self):
        for key in ("sources", "observed_in_third_party_code", "third_party_observation"):
            self.assertRejected(errors_for_route(**{key: []}), f"{key} is not allowed")

    def test_hosts_must_be_bare_names(self):
        self.assertRejected(errors_for_route(hosts=["https://api.example.com"]), "bare hostname")
        self.assertRejected(errors_for_route(hosts=["10.0.0.5"]), "IP hosts")

    def test_first_round_network_routes_need_hosts(self):
        self.assertRejected(errors_for_route(status="first_round", hosts=[], endpoints=[]), "must list their hosts")

    def test_measures_required_unless_absent(self):
        self.assertRejected(errors_for_route(measures=[]), "measures cannot be empty")
        self.assertEqual(errors_for_route(measures=[], provenance="absent"), [])

    def test_excluded_routes_explain_why(self):
        self.assertRejected(errors_for_route(status="excluded", notes=""), "explain why")

    def test_secrets_and_impersonation_are_detected_in_text(self):
        self.assertTrue(cc.check_text("f", '{"k": "' + 'sk-ant-' + 'abcdefghijkl' + '"}'))
        self.assertTrue(cc.check_text("f", '{"k": "' + 'Bearer ' + 'abcdefghijklmnopqrstuv' + '"}'))
        self.assertTrue(cc.check_text("f", "claude-code/0.2.29"))
        self.assertTrue(cc.check_text("f", '{"user_agent": "x"}'))
        self.assertEqual(cc.check_text("f", '{"name": "plain"}'), [])

    def test_unknown_extra_keys_are_tolerated(self):
        entry = good_entry(future_field={"anything": 1})
        entry["routes"][0]["another_new_field"] = [1, 2]
        self.assertEqual(cc.check_entry(entry), [])

    def test_duplicate_ids_and_ranks_are_caught(self):
        a, b = good_entry(), copy.deepcopy(good_entry())
        errors = cc.check_catalog_entries([a, b])
        self.assertRejected(errors, "duplicate provider id")
        self.assertRejected(errors, "duplicate common_use_rank")

    def test_first_round_scope_is_enforced(self):
        stray = good_entry(routes=[good_route(status="first_round")])
        self.assertRejected(cc.check_catalog_entries([stray]), "first_round routes only allowed")
        self.assertRejected(cc.check_catalog_entries([]), "claude is missing")


class DetectBlock(unittest.TestCase):
    def test_processes_must_be_a_list(self):
        entry = good_entry()
        del entry["detect"]["processes"]
        self.assertTrue(any("missing list processes" in e for e in cc.check_entry(entry)))

    def test_process_names_must_be_plain_lowercase_names(self):
        for bad in ("", "Claude", "a/b", "x" + chr(10) + "y"):
            entry = good_entry()
            entry["detect"]["processes"] = [bad]
            self.assertTrue(any("bad process name" in e for e in cc.check_entry(entry)), bad)
        entry = good_entry()
        entry["detect"]["processes"] = ["ollama app", "tool-helper_2"]
        self.assertEqual(cc.check_entry(entry), [])


class RealCatalog(unittest.TestCase):
    def test_real_catalog_is_valid(self):
        entries, errors = cc.load_catalog(ROOT / "catalog")
        self.assertEqual(errors, [])
        self.assertGreaterEqual(len(entries), 13)

    def test_the_prices_hold_together(self):
        """The makers write these relations beside their prices: a wrong digit breaks one."""
        def models(name):
            entry = json.loads((ROOT / "catalog" / name).read_text(encoding="utf-8"))
            return next(route["prices"]["models"] for route in entry["routes"] if "prices" in route)

        def assertTimes(model, rates, part, whole, times):
            self.assertAlmostEqual(rates[part], whole * times, 9, f"{model} {part}")

        claude = models("claude.json")
        self.assertLessEqual({"claude-opus-5-6", "claude-sonnet-5-6", "claude-fable-5-2", "claude-haiku-5-5"}, set(claude))
        for model, price in claude.items():
            for rates in [price["rates"], *([price["long"]["rates"]] if "long" in price else [])]:
                for part, times in {"cache_write": 1.25, "cache_write_1h": 2, "output": 5}.items():
                    assertTimes(model, rates, part, rates["input"], times)
                self.assertIn(round(rates["cache_read"] / rates["input"], 9), {0.025, 0.05, 0.1}, model)
        openai = models("openai.json")
        self.assertLessEqual({"gpt-6.3-astra", "gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"}, set(openai))
        for model, price in openai.items():
            rates = price["rates"]
            self.assertIn(round(rates["cached_input"] / rates["input"], 9), {0.05, 0.1}, model)
            if "cache_write" in rates:
                assertTimes(model, rates, "cache_write", rates["input"], 1.25)
            if "long" in price:
                self.assertEqual((price["long"]["above"], set(price["long"]["rates"])), (272000, set(rates)), model)
                for part, rate in rates.items():
                    assertTimes(model, price["long"]["rates"], part, rate, 1.5 if part == "output" else 2)

    def test_groq_is_in_the_common_set(self):
        ids = {e["id"] for e in cc.load_catalog(ROOT / "catalog")[0]}
        self.assertIn("groq", ids)

    def test_known_desktop_apps_are_detectable_by_process(self):
        expected = {
            "claude": ["claude"], "openai": ["chatgpt", "codex"], "gemini": ["gemini"],
            "antigravity": ["antigravity", "agy"], "ollama": ["ollama", "ollama app"],
        }
        entries = {e["id"]: e for e in cc.load_catalog(ROOT / "catalog")[0]}
        for provider, names in expected.items():
            self.assertEqual(entries[provider]["detect"]["processes"], names, provider)

    def test_catalog_has_a_template_for_the_manual_mode(self):
        self.assertTrue((ROOT / "catalog" / "_template.json").is_file())


if __name__ == "__main__":
    unittest.main()
