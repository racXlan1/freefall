"""Offline checks with test-only keys, an isolated key directory and mock HTTP."""

from functools import partial
import importlib.util
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import httpx


ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("desk_keys", ROOT / "src" / "desk_keys.py")
keys = importlib.util.module_from_spec(spec)
spec.loader.exec_module(keys)
KEY = "OPENROUTER_TEST_ONLY_NOT_A_REAL_KEY"
URL = "https://openrouter.ai/api/v1/models"


class OpenRouterKeys(unittest.TestCase):
    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        self.directory = Path(folder) / "FreefallDesk"
        env = {"LOCALAPPDATA": folder, "OPENROUTER_API_KEY": "must-not-be-used"}
        self.enterContext(patch.object(keys, "os", SimpleNamespace(environ=env, replace=os.replace)))
        self.system = self.enterContext(patch.object(keys, "_system_key", return_value="fake-system-deepseek"))
        self.requests = []
        self.status = 200
        self.payload = {"data": [{"id": "vendor/model:free"}]}
        transport = httpx.MockTransport(self.respond)
        self.enterContext(patch.object(httpx, "Client", partial(httpx.Client, transport=transport)))

    def respond(self, request):
        self.requests.append(request)
        return httpx.Response(self.status, json=self.payload, headers={"Location": "https://invalid.example/"})

    def dispatch(self, op, provider="openrouter", **fields):
        return keys.dispatch(dict(op=op, provider=provider, region="cn", **fields))

    def test_key_lifecycle_isolated_by_provider(self):
        self.assertTrue(self.dispatch("save", "openai", key="fake-openai-only")["ok"])
        self.assertEqual(self.dispatch("status"), {"ok": True, "source": "missing"})
        self.assertEqual(keys.read_key("openrouter", "cn"), "")
        self.assertFalse(self.requests)
        self.assertEqual(self.dispatch("save", key=KEY), {"ok": True, "source": "saved"})
        self.assertNotIn(KEY.encode(), (self.directory / "openrouter.dpapi").read_bytes())
        self.assertEqual(keys.read_key("openrouter", "cn"), KEY)
        self.assertTrue(self.dispatch("models")["ok"])
        self.assertEqual(self.requests[0].headers["Authorization"], "Bearer " + KEY)
        self.assertEqual(self.dispatch("clear"), {"ok": True, "source": "missing"})
        self.assertEqual(keys.read_key("openrouter", "cn"), "")
        self.assertEqual(keys.read_key("openai", "cn"), "fake-openai-only")
        self.system.assert_not_called()

    def test_public_catalog_uses_no_credentials_and_keeps_aliases(self):
        aliases = ["~google/gemini-hydrogen-latest", "~recursive/flint-latest:free"]
        self.payload = {"data": [{"id": name} for name in aliases + ["~~invalid", "invalid~suffix"]]}
        self.assertEqual(self.dispatch("models"), {"ok": True, "source": "missing", "models": aliases})
        self.assertEqual(len(self.requests), 1)
        self.assertEqual(str(self.requests[0].url), URL)
        self.assertNotIn("Authorization", self.requests[0].headers)
        self.system.assert_not_called()
        self.assertFalse(self.dispatch("models", "openai")["ok"])
        self.assertEqual(len(self.requests), 1)
        self.assertFalse(self.dispatch("models", "openai", key="fake-openai-only")["ok"])

    def test_catalog_capabilities_and_unsaved_key(self):
        self.payload = {"data": [
            {"id": "v/text", "architecture": {"input_modalities": ["text"]}},
            {"id": "v/unknown"},
            {"id": "v/image-only", "architecture": {"input_modalities": ["image"],
                                                      "output_modalities": ["image"]}},
            {"id": "v/vision:free", "architecture": {"input_modalities": ["image", "text"],
                                                       "output_modalities": ["text"]}},
            {"id": "v/vision:free"},
            {"id": "v/input-only", "architecture": {"input_modalities": ["image"]}},
            {"id": "v/incomplete", "architecture": None},
            {"id": "v/" + KEY}, {"id": "https://invalid.example/"}, {}, None,
        ]}
        reply = self.dispatch("models", key=KEY)
        self.assertEqual(reply, {
            "ok": True, "source": "missing",
            "models": ["v/vision:free", "v/input-only", "v/unknown", "v/incomplete", "v/text", "v/image-only"],
            "vision": {"v/text": False, "v/image-only": False, "v/vision:free": True, "v/input-only": True},
        })
        self.assertEqual(len(self.requests), 1)
        req = self.requests[0]
        self.assertEqual((req.method, str(req.url), req.headers["authorization"]), ("GET", URL, "Bearer " + KEY))
        self.assertFalse(self.directory.exists())
        self.system.assert_not_called()

    def test_large_catalog_is_not_truncated(self):
        ids = [f"example/vision-instruct-{i:05}:free" for i in range(4096)]
        self.payload = {"data": [{"id": name, "architecture": {"input_modalities": ["image"],
                                                                 "output_modalities": ["text"]}} for name in ids]}
        reply = json.loads(json.dumps(self.dispatch("models", key=KEY)))
        self.assertEqual(reply["models"], ids)
        self.assertEqual(reply["vision"], dict.fromkeys(ids, True))
        self.assertEqual(len(self.requests), 1)

    def test_errors_do_not_leak_or_redirect(self):
        self.assertFalse(self.dispatch("models", key=KEY, endpoint="https://invalid.example/")["ok"])
        self.assertFalse(self.requests)
        self.payload = {"error": KEY}
        for status in (200, 302, 401, 403, 429, 500):
            self.status = status
            reply = self.dispatch("models", key=KEY)
            self.assertFalse(reply["ok"])
            self.assertNotIn(KEY, json.dumps(reply))
        self.assertEqual([str(r.url) for r in self.requests], [URL] * 6)

    def test_existing_providers(self):
        self.payload = {"data": [{"id": "old", "input_modalities": ["image"]}]}
        self.assertEqual(self.dispatch("models", "deepseek")["vision"], {"old": True})
        self.assertEqual(self.requests[-1].headers["authorization"], "Bearer fake-system-deepseek")
        self.assertNotIn("vision", self.dispatch("models", "openai", key="fake-openai-only"))
        self.payload = {"output": {"total": 1, "models": [{"model": "qwen-test", "capabilities": ["VU"]}]}}
        self.assertEqual(self.dispatch("models", "qwen", key="fake-qwen-only")["vision"], {"qwen-test": True})
        self.system.assert_called_once()


if __name__ == "__main__":
    unittest.main()
