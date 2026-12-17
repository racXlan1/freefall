"""Run with Freefall's Python. Uses only simulated frames and mock HTTP."""

import base64
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import types
import unittest


HERE = Path(__file__).resolve()
BASE = "https://openrouter.ai/api/v1"
KEY = "OFFLINE_OPENROUTER_FIXTURE"
ERROR_MARKER = "MOCK_ERROR_MUST_NOT_APPEAR"


def loopback_only(event, args):
    if event in ("socket.connect", "socket.getaddrinfo"):
        host = args[1][0] if event == "socket.connect" else args[0]
        if host not in ("127.0.0.1", "::1", "localhost"):
            raise PermissionError("This test allows loopback connections only")


def brain():
    # Keep the actual CLI, OpenRouter adapter, JSON serialization and SSE parser.
    import httpx

    async def respond(request):
        assert request.method == "POST" and str(request.url) == BASE + "/chat/completions"
        assert request.headers["authorization"] == "Bearer " + KEY
        assert request.headers["x-title"] == "Freefall"
        body = json.loads(request.content)
        assert body["model"] == os.environ["TEST_MODEL"]
        assert body["stream"] and body["usage"]["include"]
        assert body["reasoning"]["enabled"] is False
        parts = body["messages"][-1]["content"]
        image = next(p["image_url"]["url"] for p in parts if p["type"] == "image_url")
        mime, encoded = image.split(",", 1)
        assert mime == "data:image/jpeg;base64"
        assert base64.b64decode(encoded, validate=True)[:2] == b"\xff\xd8"
        if os.environ["TEST_MODE"] in ("dry-run", "background"):
            assert any("FixtureApp" in p.get("text", "") for p in parts)
        status = int(os.environ["TEST_STATUS"])
        if status != 200:
            return httpx.Response(status, json={"error": {"message": ERROR_MARKER}})
        content = ""
        prefix = 'type "simulated"\n' if os.environ["TEST_MODE"] == "background" else ''
        for text in (prefix+'say "bl', 'ue"\ndone "blue"\n'):
            content += "data: " + json.dumps({"choices": [{"delta": {"content": text}}]}) + "\n\n"
        return httpx.Response(200, content=content + "data: [DONE]\n\n",
                              headers={"content-type": "text/event-stream"})

    real_client = httpx.AsyncClient
    httpx.AsyncClient = lambda **kw: real_client(transport=httpx.MockTransport(respond), **kw)
    del sys.argv[1]
    runpy.run_module("freefall.cli", run_name="__main__")


def worker():
    def read_key(provider, region):
        assert provider == "openrouter" and region == "cn"
        return KEY

    sys.modules["desk_keys"] = types.SimpleNamespace(read_key=read_key)
    source = HERE.parent.parent / "src" / "session.py"
    approval = sys.modules["desk_approval"] = types.ModuleType("desk_approval")
    exec(compile(source.with_name("approval.py").read_text(encoding="utf-8"), "<approval>", "exec"), vars(approval))
    session = types.ModuleType("session")
    sys.modules["session"] = session
    exec(compile(source.read_text(encoding="utf-8"), str(source), "exec"), vars(session))
    session.first_visible_pid = lambda _: 123
    launch = session.launch
    owner = None

    def offline_launch(args, env, folder, capture=False):
        nonlocal owner
        if capture:
            assert args[0] == str(session.CLIENT)
            assert args[args.index("--mode") + 1] == ("background" if os.environ["TEST_MODE"] == "background" else "dry-run")
            assert args[args.index("--brain") + 1].startswith("ws://127.0.0.1:")
            assert ("--yes" in args) == (session.V3 and os.environ["TEST_MODE"] != "test")
            if session.V3:
                assert env["FREEFALL_OWNER_TOKEN"] == owner
                assert env["FREEFALL_OWNER_BRAIN"] == args[args.index("--brain") + 1]
                assert owner not in str(args)
            else:
                assert "FREEFALL_OWNER_TOKEN" not in env
            if os.environ["TEST_MODE"] in ("dry-run", "background"):
                assert args[args.index("--private") + 1] == "FixtureApp"
                args.insert(1, "--fake")
            if "--fake" not in args or "OPENROUTER_API_KEY" in env:
                raise RuntimeError("Refusing to start a non-simulated client")
        else:
            if session.V3:
                owner = env["FREEFALL_OWNER_TOKEN"]
                assert len(bytes.fromhex(owner)) == 32 and owner not in str(args)
            assert args[5:8] == ["-m", "freefall.cli", "serve"]
            assert args[args.index("--provider") + 1] == "openrouter:" + os.environ["TEST_MODEL"]
            assert args[args.index("--host") + 1] == "127.0.0.1"
            assert env["OPENROUTER_API_KEY"] == KEY and env["FREEFALL_OPENROUTER_BASE_URL"] == BASE
            args[5:7] = [str(HERE), "--brain"]
            for name in ("TEST_MODE", "TEST_MODEL", "TEST_STATUS"):
                env[name] = os.environ[name]
        return launch(args, env, folder, capture)

    session.launch = offline_launch
    session.main()


class OpenRouterSession(unittest.TestCase):
    def exercise(self, mode="test", model="openai/gpt-4o-mini", status=200):
        request = dict(mode=mode, provider="openrouter", region="cn", model=model)
        if mode == "dry-run":
            request.update(app="FixtureApp", pid=123, task="模拟窗口中矩形是什么颜色？",
                           consent=dict(provider="openrouter", region="cn", model=model))
        with tempfile.TemporaryDirectory() as folder:
            env = {n: os.environ[n] for n in ("SystemRoot", "WINDIR") if n in os.environ}
            env.update(HOME=folder, USERPROFILE=folder, TEMP=folder, TMP=folder,
                       TEST_MODE=mode, TEST_MODEL=model, TEST_STATUS=str(status))
            proc = subprocess.run(
                [sys.executable, "-I", "-B", "-X", "utf8", str(HERE), "--worker"],
                input=json.dumps(request).encode() + b"\n", env=env, cwd=folder, capture_output=True,
                timeout=25, creationflags=subprocess.CREATE_NO_WINDOW,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual(proc.stderr, b"")
            self.assertNotIn(KEY.encode(), proc.stdout)
            self.assertNotIn(ERROR_MARKER.encode(), proc.stdout)
            self.assertFalse(list(Path(folder).glob("freefall-desk-*")))
            event = json.loads(proc.stdout.splitlines()[-1])
            self.assertEqual(event["kind"], "done" if status == 200 else "error", event)
            if mode == "test":
                self.assertIn("OpenRouter", event["text"])
            self.assertIn("blue" if status == 200 else str(status), event["text"])

    def test_simulated_screen(self):
        self.exercise()

    def test_private_analysis_with_model_suffix(self):
        self.exercise(mode="dry-run", model="~vendor/model-latest:free")

    def test_mock_background_confirmation(self):
        # Keep input live until the UI acknowledges the simulated command.
        from concurrent.futures import ThreadPoolExecutor
        request = dict(mode="background", provider="openrouter", region="cn",
                       model="openai/gpt-4o-mini", app="FixtureApp", pid=123, task="模拟发送",
                       consent=dict(provider="openrouter", region="cn", model="openai/gpt-4o-mini"))
        with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(max_workers=1) as reader:
            env = {n: os.environ[n] for n in ("SystemRoot", "WINDIR") if n in os.environ}
            env.update(HOME=folder, USERPROFILE=folder, TEMP=folder, TMP=folder,
                       TEST_MODE="background", TEST_MODEL=request["model"], TEST_STATUS="200")
            with subprocess.Popen(
                [sys.executable, "-I", "-B", "-X", "utf8", str(HERE), "--worker"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env,
                cwd=folder, creationflags=subprocess.CREATE_NO_WINDOW,
            ) as child:
                try:
                    child.stdin.write(json.dumps(request).encode() + b"\n")
                    child.stdin.flush()
                    answered = False
                    while True:
                        event = json.loads(reader.submit(child.stdout.readline).result(timeout=20))
                        if event["kind"] == "progress":
                            continue
                        if event["kind"] == "confirm":
                            self.assertFalse(answered)
                            self.assertIn('type "simulated"', event["text"])
                            reply = dict(kind="confirm.reply", id=event["id"], approved=True)
                            child.stdin.write(json.dumps(reply).encode() + b"\n")
                            child.stdin.flush()
                            answered = True
                            continue
                        self.assertEqual(event["kind"], "done", event)
                        self.assertEqual(event["text"], "blue")
                        self.assertTrue(answered)
                        break
                    self.assertEqual(child.wait(timeout=5), 0)
                finally:
                    if child.poll() is None:
                        child.kill()

    def test_provider_errors(self):
        for code in (400, 401, 402):
            with self.subTest(code=code):
                self.exercise(status=code)


if __name__ == "__main__":
    sys.addaudithook(loopback_only)
    if sys.argv[1:2] == ["--worker"]:
        worker()
    elif sys.argv[1:2] == ["--brain"]:
        brain()
    else:
        unittest.main(verbosity=2)
