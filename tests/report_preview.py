# Nothing may leave the computer that the person has not been able to read first.
# Programs and network calls are stand-ins here: this test can never send anything.
import contextlib, io, json, os, shutil, subprocess, sys, tempfile, types, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = (ROOT / "os/mkosi.extra/usr/local/bin/vetra-report").read_text(encoding="utf-8")
CODE = compile(SRC.split("<<'PY'\n", 1)[1].rsplit("\nPY", 1)[0], "vetra-report", "exec")
home = Path(tempfile.mkdtemp())
calls, posts, bad = [], [], 0
gh_works = True


def fake_run(cmd, **kw):
    calls.append(cmd)
    ok = cmd[0] != "gh" or gh_works
    return types.SimpleNamespace(returncode=0 if ok else 1, stdout="https://example.invalid/1" if cmd[:3] == ["gh", "issue", "create"] else "", stderr="")


def fake_open(req, **kw):
    posts.append(req)


subprocess.run, urllib.request.urlopen = fake_run, fake_open
shutil.which = lambda name: name
os.getuid = lambda: 1000
os.environ["XDG_RUNTIME_DIR"] = str(home)


def report(mode):
    calls.clear()
    posts.clear()
    sys.argv = ["-", mode, *(str(home / n) for n in ("errors.jsonl", "history.jsonl", "sent.txt", "telemetry.json"))]
    out, code = io.StringIO(), 0
    with contextlib.redirect_stdout(out):
        try:
            exec(CODE, {"__name__": "__main__"})
        except SystemExit as e:
            code = e.code or 0
            if isinstance(code, str):
                print(code)
                code = 1
    issues = [c for c in calls if c[:3] == ["gh", "issue", "create"]]
    return code, out.getvalue(), issues


def check(what, ok):
    global bad
    if not ok:
        bad += 1
        print("FAIL", what)


def error(message, fingerprint):
    with open(home / "errors.jsonl", "a", encoding="utf-8") as f:
        f.write(json.dumps({"ts": "2026-12-31T10:00:00", "component": "koda-bar", "code": "X", "message": message, "context": "", "fingerprint": fingerprint}) + "\n")


(home / "sent.txt").touch()
(home / "telemetry.json").write_text('{"auto_send": true}', encoding="utf-8")
error("first problem", "f1")

code, out, issues = report("--send")
check("sending without having read it", code != 0 and not issues and not posts and "--preview" in out)

code, out, issues = report("--auto")
check("the automatic run sends", not issues and not posts)
check("the automatic run tells the person", any(c[0] == "notify-send" for c in calls))
code, out, issues = report("--send")
check("sending what only the automatic run has seen", code != 0 and not issues)
report("--auto")
check("the same report is announced twice", not any(c[0] == "notify-send" for c in calls))

code, shown, issues = report("--preview")
check("the preview sends", not issues and not posts)
check("the preview is incomplete", "first problem" in shown and "PUBLIC" in shown)

error("second problem, after the preview", "f2")
code, out, issues = report("--send")
check("not sent after the preview", code == 0 and len(issues) == 1)
sent = issues[0][issues[0].index("--body") + 1] if issues else "?"
title = issues[0][issues[0].index("--title") + 1] if issues else "?"
check("something else was sent than shown", sent in shown and title in shown and "second problem" not in sent)
check("the shown error counts as sent, the new one does not", (home / "sent.txt").read_text().split() == ["f1"])
code, out, issues = report("--send")
check("sent twice", code != 0 and not issues)

# An address of one's own gets the same text
(home / "telemetry.json").write_text('{"webhook_url": "https://collector.invalid/x"}', encoding="utf-8")
code, shown, _ = report("--preview")
check("the preview does not name the address", "collector.invalid" in shown)
gh_works = False
report("--send")
body = json.loads(posts[0].data) if posts else {}
check("the address got another text", body.get("body", "?") in shown and "second problem" in body.get("body", ""))

shutil.rmtree(home)
print("bad", bad)
sys.exit(1 if bad else 0)
