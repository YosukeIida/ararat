#!/usr/bin/env python3
"""Tests for engine/scripts/release-watch, on recorded API responses.

Run: uv run --no-project python engine/scripts/tests/test_release_watch.py

The November 19 fixtures cover the pin, tags and feed. December samples cover rollout fractions.

  build-inputs.toml         a copy of engine/build-inputs.toml at the recording
  ungoogled-tags.json       api.github.com/repos/ungoogled-software/ungoogled-chromium/tags?per_page=20
  chromereleases-feed.json  chromereleases.googleblog.com/feeds/posts/default?alt=json&max-results=6

Serving intervals and desktop stable articles are synthetic. No test reaches the network.
"""

import importlib.machinery
import importlib.util
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime, timezone
from io import StringIO
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "fixtures"
SCRIPT = HERE.parent / "release-watch"

# the script is loaded by path, which would otherwise leave a __pycache__ in
# engine/scripts beside a file that git tracks as a script
sys.dont_write_bytecode = True
_loader = importlib.machinery.SourceFileLoader("release_watch", str(SCRIPT))
_spec = importlib.util.spec_from_loader("release_watch", _loader)
rw = importlib.util.module_from_spec(_spec)
_loader.exec_module(rw)

PIN = "159.0.8154.113"


def history():
    rows = json.loads(fixture("versionhistory-stable.json"))
    for day, row in enumerate(reversed(rows), 20):
        row["serving"] = {"startTime": f"2026-12-{day}T00:00:00Z"}
    return rows


def fixture(name):
    return (FIXTURES / name).read_text()


def feed_entry(title, body, published="2026-11-17T10:00:00.000-08:00"):
    """One entry in the shape the Blogger JSON feed returns."""
    return {
        "title": {"$t": title},
        "published": {"$t": published},
        "content": {"$t": body},
    }


class FakeFetch:
    """Answers the script's URLs from the fixtures; fails on anything else."""

    def __init__(self, feed=None, releases=None):
        self.feed = feed
        self.releases = releases
        self.urls = []

    def __call__(self, url):
        self.urls.append(url)
        if url == rw.STABLE_URL:
            return json.dumps({"releases": self.releases if self.releases is not None else history()})
        if url == rw.TAGS_URL:
            return fixture("ungoogled-tags.json")
        if url.startswith(rw.FEED_URL + "&start-index="):
            return '{"feed":{"entry":[]}}'
        if url == rw.FEED_URL:
            return json.dumps(self.feed) if self.feed is not None else fixture("chromereleases-feed.json")
        raise AssertionError(f"unexpected URL: {url}")


class BuildInputs(unittest.TestCase):
    def test_reads_the_pin_and_the_base_tag(self):
        inputs = rw.read_build_inputs(FIXTURES / "build-inputs.toml")
        self.assertEqual(inputs["chromium_version"], "157.0.8103.39")
        self.assertEqual(inputs["ungoogled_tag"], "157.0.8103.38-1")

    def test_this_tree_pins_a_tag_too(self):
        inputs = rw.read_build_inputs(SCRIPT.parents[1] / "build-inputs.toml")
        self.assertIn("ungoogled_tag", inputs)


class Versions(unittest.TestCase):
    def test_milestone_bumps_outrank_patch_bumps(self):
        self.assertLess(rw.version_key("157.0.8103.99"), rw.version_key("158.0.8127.18"))

    def test_tag_revision_breaks_a_tie(self):
        self.assertLess(rw.tag_key("157.0.8103.38-1"), rw.tag_key("157.0.8103.38-2"))

    def test_a_version_that_is_not_one_is_refused(self):
        with self.assertRaises(rw.WatchError):
            rw.version_key("157.0.8103")
        with self.assertRaises(rw.WatchError):
            rw.tag_key("master")


class Tags(unittest.TestCase):
    def test_takes_the_newest_tag_by_version(self):
        self.assertEqual(rw.pick_latest_tag(json.loads(fixture("ungoogled-tags.json"))), "157.0.8103.78-1")

    def test_position_in_the_list_does_not_decide(self):
        payload = json.loads(fixture("ungoogled-tags.json"))
        self.assertEqual(rw.pick_latest_tag(list(reversed(payload))), "157.0.8103.78-1")

    def test_refuses_a_page_of_non_version_tags(self):
        with self.assertRaises(rw.WatchError):
            rw.pick_latest_tag([{"name": "master"}])


class Security(unittest.TestCase):
    def test_an_early_stable_is_unknown(self):
        # the recorded feed names 159.0.8154.13 only in the early stable post,
        # which carries no CVE list
        feed = json.loads(fixture("chromereleases-feed.json"))
        self.assertEqual(rw.security_state(FakeFetch(feed), {"159.0.8154.13"}), "unknown")

    def test_a_version_the_feed_has_left_behind_is_unknown(self):
        feed = json.loads(fixture("chromereleases-feed.json"))
        self.assertEqual(rw.security_state(FakeFetch(feed), {"156.0.8078.80"}), "unknown")

    def test_a_stable_post_counts_high_and_ignores_medium(self):
        feed = {
            "feed": {
                "entry": [
                    feed_entry(
                        rw.STABLE_DESKTOP_POST,
                        "The Stable channel has been updated to 157.0.8103.39 for Mac. "
                        "$5000 : High CVE-2026-1234: Use after free in Blink. "
                        "$3000 : Medium CVE-2026-5678: Out of bounds read in V8.",
                    )
                ]
            }
        }
        self.assertEqual(rw.security_state(FakeFetch(feed), {"157.0.8103.39"}), {"high": 1, "critical": 0})

    def test_table_rows_keep_severity_with_their_cve(self):
        body = (f"{PIN}<table><tr><td>CVE-2026-1234</td><td>High</td></tr>"
                "<tr><td>CVE-2026-5678</td><td>Critical</td></tr></table>")
        fetch = FakeFetch({"feed": {"entry": [feed_entry(rw.STABLE_DESKTOP_POST, body)]}})
        self.assertEqual(rw.security_state(fetch, {PIN}), {"high": 1, "critical": 1})

    def test_a_stable_post_without_cves_has_zero_counts(self):
        feed = {
            "feed": {
                "entry": [
                    feed_entry(
                        rw.STABLE_DESKTOP_POST,
                        "The Stable channel has been updated to 157.0.8103.39 for Mac. "
                        "This update includes no security fixes.",
                    )
                ]
            }
        }
        self.assertEqual(rw.security_state(FakeFetch(feed), {"157.0.8103.39"}), {"high": 0, "critical": 0})

    def test_a_mac_patch_in_slash_notation_matches(self):
        feed = {"feed": {"entry": [
            feed_entry(
                rw.STABLE_DESKTOP_POST,
                "The Stable channel has been updated to 142.0.7444.175/.176 for Windows/Mac. "
                "Critical CVE-2026-1234.",
            ),
        ]}}
        self.assertEqual(rw.security_state(FakeFetch(feed), {"142.0.7444.176"}), {"high": 0, "critical": 1})

    def test_a_post_for_another_version_is_not_read(self):
        feed = {
            "feed": {
                "entry": [
                    feed_entry(
                        rw.STABLE_DESKTOP_POST,
                        "The Stable channel has been updated to 157.0.8103.38 for Mac. "
                        "CVE-2026-1234: Use after free in Blink.",
                    )
                ]
            }
        }
        self.assertEqual(rw.security_state(FakeFetch(feed), {"157.0.8103.39"}), "unknown")

    def test_a_beta_post_for_the_version_is_not_read(self):
        feed = {
            "feed": {
                "entry": [
                    feed_entry(
                        "Chrome Beta for Desktop Update",
                        "Beta has been updated to 157.0.8103.39. CVE-2026-1234 is listed.",
                    )
                ]
            }
        }
        self.assertEqual(rw.security_state(FakeFetch(feed), {"157.0.8103.39"}), "unknown")

    def test_a_release_whose_version_run_on_is_not_a_match(self):
        feed = {
            "feed": {
                "entry": [
                    feed_entry(
                        rw.STABLE_DESKTOP_POST,
                        "The Stable channel has been updated to 157.0.8103.390 for Mac. CVE-2026-1: x.",
                    )
                ]
            }
        }
        self.assertEqual(rw.security_state(FakeFetch(feed), {"157.0.8103.39"}), "unknown")


class Run(unittest.TestCase):
    def inputs(self, pinned, base_tag):
        handle = tempfile.NamedTemporaryFile("w", suffix=".toml", delete=False)
        with handle as stream:
            stream.write(f'chromium_version = "{pinned}"\nungoogled_tag = "{base_tag}"\n')
        self.addCleanup(Path(handle.name).unlink)
        return Path(handle.name)

    def test_early_milestone_and_new_base_tag_do_not_trigger_an_update(self):
        report, code = rw.run(FakeFetch(), self.inputs(PIN, "157.0.8103.38-1"))
        self.assertEqual(code, 0)
        self.assertEqual(report["stable"], PIN)
        self.assertEqual(report["early"], {"version": "160.0.8195.44", "fraction": 0.005})
        self.assertEqual(report["behind_days"], 0)
        self.assertEqual(report["base_tag_latest"], "157.0.8103.78-1")

    def test_pin_ahead_of_stable_has_no_lag(self):
        report, code = rw.run(FakeFetch(), self.inputs("160.0.8195.45", "157.0.8103.78-1"))
        self.assertEqual((code, report["behind_days"]), (0, 0))

    def test_partial_rollout_does_not_start_the_clock(self):
        rows = history()
        inputs = self.inputs(PIN, "157.0.8103.78-1")
        rows[0]["fraction"] = 0.99
        report, code = rw.run(FakeFetch(releases=rows), inputs)
        self.assertEqual((code, report["stable"]), (0, PIN))
        rows[0]["fraction"] = 1
        report, code = rw.run(FakeFetch(releases=rows), inputs, datetime(2026, 12, 26, tzinfo=timezone.utc))
        self.assertEqual((code, report["stable"], report["behind_days"]), (10, rows[0]["version"], 1))
        self.assertIsNone(report["early"])
        self.assertEqual(report["security"], "unknown")

    def test_lag_and_unique_cves_cover_all_unpinned_full_releases(self):
        rows = history()
        rows[0]["fraction"] = 1
        posts = [
            feed_entry(rw.STABLE_DESKTOP_POST, f"{PIN}. <b>High</b>&nbsp;CVE-2026-1234"),
            feed_entry(rw.STABLE_DESKTOP_POST, "160.0.8195.45 High CVE-2026-1234 Critical CVE-2026-5678"),
            feed_entry(rw.STABLE_DESKTOP_POST, "160.0.8195.44 High CVE-2026-9999"),
        ]
        for entries, expected in [(posts, {"high": 1, "critical": 1}), (posts[1:], "unknown")]:
            fetch = FakeFetch({"feed": {"entry": entries}}, rows[::-1])
            report, code = rw.run(fetch, FIXTURES / "build-inputs.toml", datetime(2026, 12, 26, tzinfo=timezone.utc))
            self.assertEqual((code, report["behind_days"]), (10, 4))
            self.assertEqual(report["security"], expected)

    def test_older_pages_contribute_to_lag_and_cve_counts(self):
        rows = history()
        rows[0]["fraction"] = 1
        payloads = {
            rw.STABLE_URL: {"releases": rows[:2], "nextPageToken": "more"},
            rw.STABLE_URL + "&pageToken=more": {"releases": rows[2:]},
            rw.TAGS_URL: [{"name": "157.0.8103.78-1"}],
            rw.FEED_URL: {"feed": {"link": [{"rel": "next"}], "entry": [
                feed_entry(rw.STABLE_DESKTOP_POST, "160.0.8195.45 High CVE-2026-1234"),
            ]}},
            rw.FEED_URL + "&start-index=2": {"feed": {"entry": [
                feed_entry(rw.STABLE_DESKTOP_POST, f"{PIN} High CVE-2026-4321"),
            ]}},
        }
        report, code = rw.run(lambda url: json.dumps(payloads[url]), FIXTURES / "build-inputs.toml",
                              datetime(2026, 12, 26, tzinfo=timezone.utc))
        self.assertEqual((code, report["behind_days"]), (10, 4))
        self.assertEqual(report["security"], {"high": 2, "critical": 0})

    def test_ended_and_same_milestone_rollouts_are_not_previews(self):
        rows = history()
        rows[1]["serving"]["endTime"] = "2026-12-25T00:00:00Z"
        rows[0].update(version="159.0.8154.114", fraction=0.5)
        report, code = rw.run(FakeFetch(releases=rows), self.inputs(PIN, "157.0.8103.78-1"))
        self.assertEqual(code, 0)
        self.assertIsNone(report["early"])

    def test_refuses_missing_full_release_invalid_fraction_or_missing_time(self):
        for rows in [[], history()[:2], [{"fraction": 1, "version": PIN}], [dict(history()[0], fraction=2)]]:
            with self.assertRaises(rw.WatchError):
                rw.run(FakeFetch(releases=rows), FIXTURES / "build-inputs.toml")

    def test_timeout_retries_and_reports_the_source_and_reason(self):
        error = StringIO()
        with (
            patch.object(rw.urllib.request, "urlopen", side_effect=TimeoutError("timed out")) as request,
            patch("time.sleep"),
            redirect_stderr(error),
        ):
            self.assertEqual(rw.main([]), 2)
        self.assertEqual(request.call_count, 3)
        self.assertIn(rw.STABLE_URL, error.getvalue())
        self.assertIn("timed out", error.getvalue())

    def test_temporary_http_failure_recovers_but_bad_request_stops(self):
        with patch.object(rw.urllib.request, "urlopen") as request, patch("time.sleep"):
            response = request.return_value
            response.__enter__.return_value.read.return_value = b"{}"
            request.side_effect = [
                rw.urllib.error.HTTPError(rw.TAGS_URL, 503, "Unavailable", {}, None),
                response,
                rw.urllib.error.HTTPError(rw.TAGS_URL, 400, "Bad Request", {}, None),
            ]
            self.assertEqual(rw.http_get(rw.TAGS_URL), "{}")
            with self.assertRaisesRegex(rw.WatchError, "api.github.com.*400"):
                rw.http_get(rw.TAGS_URL)
            self.assertEqual(request.call_count, 3)

    def test_a_manifest_without_the_tag_is_refused(self):
        path = self.inputs("157.0.8103.39", "")
        with self.assertRaises(rw.WatchError):
            rw.run(FakeFetch(), path)

    def test_a_network_failure_surfaces_as_a_watch_error(self):
        def broken(url):
            raise rw.WatchError(f"{url}: timed out")

        with self.assertRaises(rw.WatchError):
            rw.run(broken, FIXTURES / "build-inputs.toml")

    def test_a_response_that_is_not_json_is_refused(self):
        with self.assertRaises(rw.WatchError):
            rw.load_json("<html>not found</html>", rw.STABLE_URL)

    def test_malformed_feeds_exit_two_with_a_message(self):
        malformed = [
            [],
            {"feed": []},
            {"feed": {}},
            {"feed": {"entry": {}}},
            {"feed": {"entry": [None]}},
            {"feed": {"entry": [{"title": "bad", "content": {"$t": "body"}}]}},
            {"feed": {"entry": [{"title": {"$t": rw.STABLE_DESKTOP_POST}, "content": "bad"}]}},
            {"feed": {"entry": [feed_entry(1, "body")]}},
            {"feed": {"entry": [feed_entry(rw.STABLE_DESKTOP_POST, None)]}},
            {"feed": {"entry": [
                feed_entry(rw.STABLE_DESKTOP_POST, "Updated to 159.0.8154.13 for Mac. CVE-2026-1234."),
                {},
            ]}},
        ]
        for feed in malformed:
            with self.subTest(feed):
                error = StringIO()
                with (
                    patch.object(rw, "http_get", FakeFetch(feed)),
                    patch.dict(rw.os.environ, {"ARARAT_BUILD_INPUTS": str(FIXTURES / "build-inputs.toml")}),
                    redirect_stderr(error),
                    redirect_stdout(StringIO()) as output,
                ):
                    self.assertEqual(rw.main([]), 2)
                self.assertIn("Chrome Releases feed", error.getvalue())
                self.assertEqual(output.getvalue(), "")

    def test_invalid_utf8_exits_two_with_a_message(self):
        error = StringIO()
        with (
            patch.object(rw.urllib.request, "urlopen") as urlopen,
            patch.dict(rw.os.environ, {"ARARAT_BUILD_INPUTS": str(FIXTURES / "build-inputs.toml")}),
            redirect_stderr(error),
        ):
            urlopen.return_value.__enter__.return_value.read.return_value = b"\xff"
            self.assertEqual(rw.main([]), 2)
        self.assertIn("UTF-8", error.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
