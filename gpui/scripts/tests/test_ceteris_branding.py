"""Ceteris identity contract for the GPUI build.

Guards the names that must never collide with Pebrel, Nebula or the Electron
Ceteris build: binaries, data directory, environment variables, hook pipe and
envelope, Credential Manager service and the Windows app id. Do not add
compatibility exceptions here; old names must fail loud instead.
"""

import re
import tomllib
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
APP_SOURCES = ("pebrel_app/src", "pebrel_hook/src", "pebrel_settings/src", "pebrel_terminal/src")


class CeterisBrandingTests(unittest.TestCase):
    def source(self, path):
        return (ROOT / path).read_text(encoding="utf-8-sig")

    def manifest(self, path):
        return tomllib.loads(self.source(path))

    def test_visible_identity_and_binaries_use_ceteris(self):
        brand = self.source("pebrel_app/src/brand.rs")
        self.assertIn("CHANNEL.display_name()", brand)
        self.assertIn("CHANNEL.windows_app_id()", brand)
        channel = self.source("pebrel_settings/src/channel.rs")
        self.assertIn('Self::Stable => "Ceteris",', channel)
        self.assertIn('Self::Stable => "com.fanisting.ceteris.next",', channel)
        self.assertIn('bin_name = "ceteris"', self.source("pebrel_app/src/cli.rs"))
        app = self.manifest("pebrel_app/Cargo.toml")
        self.assertEqual(app["package"]["default-run"], "ceteris")
        self.assertEqual([target["name"] for target in app["bin"]], ["ceteris", "ceteris-cli"])
        hook = self.manifest("pebrel_hook/Cargo.toml")
        self.assertEqual([target["name"] for target in hook["bin"]], ["ceteris-hook"])
        self.assertIn('DEFAULT_CLASS: &str = "Ceteris";', self.source("pebrel_app/src/config/window.rs"))

    def test_data_directory_is_separate_from_the_electron_app(self):
        paths = self.source("pebrel_settings/src/paths.rs")
        self.assertIn("CHANNEL.data_dir_name()", paths)
        self.assertIn('Self::Stable => "CeterisNext",', self.source("pebrel_settings/src/channel.rs"))
        self.assertIn('variable("CETERIS_CONFIG_DIR")', paths)
        self.assertNotIn("migrate_legacy_data", paths)
        self.assertNotIn("migrate_legacy_data", self.source("pebrel_app/src/main.rs"))

    def test_hook_transport_uses_ceteris_names(self):
        windows = self.source("pebrel_app/src/ai_hook/windows.rs")
        self.assertIn(r'\\.\pipe\ceteris-notify-', windows)
        self.assertIn('"ceteris-hook/1"', self.source("pebrel_app/src/ai_hook/protocol.rs"))
        self.assertIn('"ceteris-hook/1 source=', self.source("pebrel_hook/src/main.rs"))
        self.assertIn('pub const SERVICE: &str = "CeterisNext";', self.source("pebrel_app/src/platform/credentials.rs"))

    def test_sources_carry_no_pebrel_or_nebula_environment_variables(self):
        pattern = re.compile(r"\b(?:PEBREL|NEBULA)_[A-Z0-9_]+")
        offenders = []
        for root in APP_SOURCES:
            for path in (ROOT / root).rglob("*"):
                if path.suffix not in {".rs", ".ps1", ".sh", ".py", ".js", ".ts", ".mjs"}:
                    continue
                for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
                    if pattern.search(line):
                        offenders.append(f"{path.relative_to(ROOT)}:{number}")
        self.assertEqual(offenders, [])

    def test_no_update_feed_or_sponsor_link(self):
        for root in APP_SOURCES:
            for path in (ROOT / root).rglob("*.rs"):
                text = path.read_text(encoding="utf-8-sig")
                with self.subTest(path=str(path.relative_to(ROOT))):
                    self.assertNotIn("github.com/Kuddev/pebrel/releases", text)
                    self.assertNotIn("api.github.com/repos/Kuddev", text)
                    self.assertNotIn("aiapi.bot", text)
                    self.assertNotIn("raw.githubusercontent.com/pebrel-community", text)


if __name__ == "__main__":
    unittest.main()
