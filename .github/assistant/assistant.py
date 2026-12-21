#!/usr/bin/env python3
"""Repository assistant: one comment written by Claude on the new issues and pull requests of
outside contributors, and on a maintainer's `/assistant <request>` comment. Used by
.github/workflows/assistant.yml.

Three commands, each run in its own process with only the credentials it needs:

    assistant.py context --out context.json   # reads GitHub (GH_TOKEN, read-only); standard library
    assistant.py draft --context context.json --out comment.md   # calls Claude (federated identity)
    assistant.py post --comment comment.md     # comments on GitHub (GH_TOKEN); standard library

The model gets no tools: it reads the text it is given and writes one comment. Code, not the
model, decides what it reads and where the comment goes, and `post` checks the comment before
publishing it (no mentions, no images, no hidden HTML, links only to this repository, a length
cap). Only `draft` needs the Anthropic SDK (requirements.txt, pinned with hashes).
"""
import argparse
import base64
import json
import os
import re
import secrets
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
API = "https://api.github.com"
# Authors the assistant does not answer, and the only ones who may send it a request.
TRUSTED = {"OWNER", "MEMBER", "COLLABORATOR"}
COMMAND = "/assistant"
DEFAULT_MODEL = "claude-opus-5-5"
# Models that accept the server-side refusal fallback (`fallbacks: "default"`).
FALLBACK_MODELS = {"claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-5", "claude-fable-5-2", "claude-fable-5-1"}
EFFORT = "high"
NO_COMMENT = "NO_COMMENT"
# The model's answer when an issue or pull request has nothing to do with Khairan: no comment.
OFF_TOPIC = "OFF_TOPIC:"
# Input caps, so that one huge issue or diff cannot run up the bill. The model is told when a
# part was cut, and says so.
MAX_BODY = 20_000
MAX_COMMENTS = 30
MAX_COMMENT = 5_000
MAX_DIFF = 300_000
MAX_OPEN_ISSUES = 200
# Output cap, after sanitizing.
MAX_REPLY = 6_000
ZWSP = "​"  # zero-width space: breaks a mention or a reference without changing the text


class Skip(Exception):
    """The event is not for the assistant."""


# Which issue or pull request, and what to do.


def target(event_name: str, event: dict, dispatch_number: str = "") -> dict:
    """What the assistant should do for this event, or `Skip`.

    The workflow's `if:` filters the same way; this repeats the check so that the script never
    answers a maintainer's own issue or a stranger's command, whatever started it.
    """
    if event_name == "workflow_dispatch":
        if not str(dispatch_number).isdigit():
            raise Skip(f"no valid issue or pull request number: {dispatch_number!r}")
        return {"number": int(dispatch_number), "task": None, "request": ""}
    if event_name == "issues":
        item, task = event["issue"], "issue"
    elif event_name == "pull_request_target":
        item, task = event["pull_request"], "pull_request"
    elif event_name == "issue_comment":
        comment = event["comment"]
        if comment["user"].get("type") != "User" or comment.get("author_association") not in TRUSTED:
            raise Skip("only a maintainer may send the assistant a request")
        match = re.match(rf"\s*{re.escape(COMMAND)}(?:\s+|$)(.*)", comment.get("body") or "", re.S)
        if not match:
            raise Skip(f"the comment does not start with {COMMAND}")
        return {"number": event["issue"]["number"], "task": "request", "request": match.group(1).strip()}
    else:
        raise Skip(f"unexpected event {event_name}")
    if event.get("action") != "opened":
        raise Skip(f"{task} {event.get('action')}: only new ones are answered")
    if item["user"].get("type") != "User":
        raise Skip(f"{task} opened by a bot")
    if item.get("author_association") in TRUSTED:
        raise Skip(f"{task} opened by a maintainer")
    return {"number": item["number"], "task": task, "request": ""}


# GitHub (standard library only).


def github(path: str, accept: str = "application/vnd.github+json", data: dict | None = None):
    req = urllib.request.Request(
        API + path,
        data=None if data is None else json.dumps(data).encode(),
        method="GET" if data is None else "POST",
        headers={
            "Accept": accept,
            "Authorization": f"Bearer {os.environ['GH_TOKEN']}",
            "User-Agent": "steno-repository-assistant",
            "X-GitHub-Api-Version": "2022-11-28",
        },
    )
    with urllib.request.urlopen(req, timeout=60) as r:
        body = r.read().decode("utf-8", errors="replace")
    return body if accept.endswith("diff") else json.loads(body)


def cut(text: str | None, limit: int) -> tuple[str, bool]:
    text = text or ""
    return (text, False) if len(text) <= limit else (text[:limit], True)


def gather(repo: str, goal: dict) -> dict:
    n = goal["number"]
    issue = github(f"/repos/{repo}/issues/{n}")
    is_pr = "pull_request" in issue
    task = goal["task"] or ("pull_request" if is_pr else "issue")
    body, body_cut = cut(issue.get("body"), MAX_BODY)
    ctx = {
        "repo": repo,
        "number": n,
        "task": task,
        "kind": "pull_request" if is_pr else "issue",
        "request": goal["request"],
        "title": issue.get("title") or "",
        "author": issue["user"]["login"],
        "author_association": issue.get("author_association") or "",
        "body": body,
        "body_cut": body_cut,
        "comments": [],
    }
    if issue.get("comments"):
        comments = github(f"/repos/{repo}/issues/{n}/comments?per_page=100")[-MAX_COMMENTS:]
        for c in comments:
            text, was_cut = cut(c.get("body"), MAX_COMMENT)
            ctx["comments"].append(
                {"author": c["user"]["login"], "association": c.get("author_association") or "", "body": text, "cut": was_cut}
            )
    if is_pr:
        pr = github(f"/repos/{repo}/pulls/{n}")
        ctx["pull_request"] = {
            "base": pr["base"]["ref"],
            "head": pr["head"]["label"],
            "changed_files": pr.get("changed_files"),
            "additions": pr.get("additions"),
            "deletions": pr.get("deletions"),
        }
        try:
            # The diff as text: the pull request's code is never checked out nor run.
            ctx["diff"], ctx["diff_cut"] = cut(github(f"/repos/{repo}/pulls/{n}", accept="application/vnd.github.diff"), MAX_DIFF)
        except urllib.error.HTTPError as e:  # too large for the API
            ctx["diff"], ctx["diff_cut"] = "", True
            print(f"diff unavailable: HTTP {e.code}", file=sys.stderr)
    if task == "issue":
        listed = []
        for page in (1, 2):
            batch = github(f"/repos/{repo}/issues?state=open&per_page=100&page={page}")
            listed += [f"#{i['number']} {i['title']}" for i in batch if "pull_request" not in i and i["number"] != n]
            if len(batch) < 100:
                break
        ctx["open_issues"] = listed[:MAX_OPEN_ISSUES]
    # AGENTS.md holds the rules the checklist in system.md refers to: only a review needs it.
    names = ("CONTRIBUTING.md", "AGENTS.md") if is_pr else ("CONTRIBUTING.md",)
    ctx["guidelines"] = {name: (ROOT / name).read_text() for name in names}
    return ctx


# Claude.


def user_message(ctx: dict, nonce: str) -> str:
    """The material for the comment. What came from GitHub sits inside a tag named with a random
    nonce, which its authors cannot guess, so they cannot close it early."""
    tag = f"untrusted-{nonce}"

    def data(name: str, text: str) -> str:
        return f'<{tag} part="{name}">\n{text}\n</{tag}>'

    parts = [f"task: {ctx['task']}", f"repository: {ctx['repo']}", f"{ctx['kind'].replace('_', ' ')}: #{ctx['number']}"]
    for name, text in ctx["guidelines"].items():
        parts.append(f'<project-{nonce} file="{name}">\n{text}\n</project-{nonce}>')
    if ctx["task"] == "request":
        parts.append(f"A maintainer asks: {ctx['request'] or '(no request text: give a short first response)'}")
    parts.append(f"Author: {ctx['author']} ({ctx['author_association'].lower() or 'unknown'})")
    parts.append(data("title", ctx["title"]))
    parts.append(data("description", ctx["body"] or "(empty)"))
    if ctx["body_cut"]:
        parts.append("The description was cut: only its beginning is shown.")
    for i, c in enumerate(ctx["comments"], 1):
        parts.append(f"Comment {i} by {c['author']} ({c['association'].lower()}):")
        parts.append(data(f"comment {i}", c["body"]))
    if "pull_request" in ctx:
        p = ctx["pull_request"]
        parts.append(
            f"Pull request: {p['head']} into {p['base']}, {p['changed_files']} files, +{p['additions']} -{p['deletions']}"
        )
        if ctx["diff"]:
            parts.append(data("diff", ctx["diff"]))
        if ctx["diff_cut"]:
            parts.append(
                "The diff was cut or is unavailable: you saw only part of it. Say that your review covers part of the change."
            )
    if "open_issues" in ctx:
        parts.append(data("open issues", "\n".join(ctx["open_issues"]) or "(none)"))
    return "\n\n".join(parts)


def draft(ctx: dict, model: str) -> str:
    """The comment Claude writes, or "" when it has nothing to say or declined."""
    import anthropic  # only this command needs the SDK

    # Credentials from the environment: Workload Identity Federation in the workflow (the
    # ANTHROPIC_FEDERATION_* variables). The Anthropic token lasts about 10 minutes and the GitHub
    # token behind it can be exchanged once, so the call and its retry must fit in that time.
    client = anthropic.Anthropic(timeout=240.0, max_retries=1)
    extra = {"betas": ["server-side-fallback-2026-07-01"], "fallbacks": "default"} if model in FALLBACK_MODELS else {}
    try:
        response = client.beta.messages.create(
            model=model,
            max_tokens=16000,
            system=(HERE / "system.md").read_text(),
            messages=[{"role": "user", "content": user_message(ctx, secrets.token_hex(16))}],
            output_config={"effort": EFFORT},
            **extra,
        )
    except anthropic.WorkloadIdentityError as e:  # the GitHub token was refused in exchange
        sys.exit(f"Anthropic API: federated sign-in failed: {e}\n"
                 "(the Console's workload identity history gives the reason)")
    except anthropic.AuthenticationError:
        sys.exit("Anthropic API: authentication failed (federation rule and variables of the `assistant` environment;\n"
                 "the Console's workload identity history gives the reason)")
    except anthropic.PermissionDeniedError:
        sys.exit("Anthropic API: permission denied (the rule's scope or workspace, this model, or the spend limit)")
    except anthropic.NotFoundError:
        sys.exit(f"Anthropic API: unknown model {model!r} (variable ASSISTANT_MODEL)")
    except anthropic.RateLimitError:
        sys.exit("Anthropic API: rate limited, even after retries")
    except anthropic.APIStatusError as e:
        sys.exit(f"Anthropic API: HTTP {e.status_code}: {e.message}")
    except anthropic.APIConnectionError:
        sys.exit("Anthropic API: network error")
    u = response.usage
    print(f"{response.model}: {u.input_tokens} input tokens, {u.output_tokens} output tokens, request {response._request_id}")
    if response.stop_reason == "refusal":
        details = getattr(response, "stop_details", None)
        category = getattr(details, "category", None)
        print(f"declined (refusal, {category}): no comment")
        return ""
    if response.stop_reason != "end_turn":
        sys.exit(f"unexpected stop reason {response.stop_reason}: no comment")
    return verdict("".join(b.text for b in response.content if b.type == "text"))


def verdict(text: str) -> str:
    """The comment to post, or "" for `NO_COMMENT` and `OFF_TOPIC: <why>`. The reason goes to
    the job's log only, never to a rendered page: the model wrote it after reading outside text."""
    text = text.strip()
    if text == NO_COMMENT:
        return ""
    if text.startswith(OFF_TOPIC):
        reason = " ".join(text[len(OFF_TOPIC):].split())[:300]
        print(f"not about Khairan, no comment: {reason!r}")
        return ""
    return text


# The comment.

LINK = re.compile(r"(?<!`)(?:https?://|www\.)[^\s<>()\[\]`]+", re.I)
MD_LINK = re.compile(r"\[([^\]]*)\]\(\s*<?([^)\s>]*)>?[^)]*\)")
# What MD_LINK misses (a link text with brackets, say): any `](` left whose target is not ours.
INLINE_LINK = re.compile(r"\](?=\(\s*<?([^)\s>]*))")
# A link reference definition (`[label]: target`), also inside a quote or a list item.
REF_DEF = re.compile(r"^((?:[ \t]*(?:>|(?:[-+*]|\d{1,9}[.)])(?=[ \t])))*[ \t]*\[(?:\\.|[^\\\[\]])*\])(?=:)", re.M)
# `<scheme:…>`: a link whatever the scheme, even one LINK does not recognize.
AUTOLINK = re.compile(r"<([a-z][a-z0-9.+-]{1,31}:[^\s<>]*)>", re.I)
EMAIL = re.compile(r"(?<![\w.+`/:-])(?:(?:mailto|xmpp):)?[\w.+-]+@[\w-]+(?:\.[\w-]+)+", re.I)
ENTITY = re.compile(r"&(?=#\d+;|#x[0-9a-f]+;|[a-z][a-z0-9]*;)", re.I)
OWN = re.compile(r"(?:https?://)?(?:www\.)?github\.com/khairan-app/khairan(?:[/?#][^\s\\]*)?$", re.I)
# `/../`, also percent-encoded, would leave the repository once the browser resolves the path.
OUT_OF_PATH = re.compile(r"/(?:\.|%2e){1,2}(?:[/?#]|$)|%2f|%5c", re.I)


def own(url: str) -> bool:
    """Whether a link target stays in this repository."""
    return bool(OWN.match(url)) and not OUT_OF_PATH.search(re.split(r"[?#]", url, maxsplit=1)[0])


def sanitize(text: str) -> str:
    """The comment as it may be published: whatever the model was led to write, it pings no one,
    shows no image, hides nothing, and links nowhere but this repository."""
    t = text.strip()
    t = ENTITY.sub("&amp;", t)  # `&#47;` and the like would spell a link the checks below miss
    t = re.sub(r"<!--.*?(?:-->|$)", "", t, flags=re.S)  # hidden HTML comments
    t = re.sub(r"<\s*/?\s*(?:a|area|base|img|picture|source|video|audio|iframe|object|embed|svg|style|script|link|meta|form|input)\b[^>]*>", "", t, flags=re.I)
    t = re.sub(r"!\[([^\]]*)\]\([^)]*\)", r"\1", t)  # Markdown images: keep the alt text
    t = re.sub(r"!\[([^\]]*)\]\[[^\]]*\]", r"\1", t)
    t = re.sub(r"(?<![\w`])@(?=[A-Za-z0-9])", "@" + ZWSP, t)  # mentions of users and teams
    t = re.sub(r"\b([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)#(?=\d)", r"\1#" + ZWSP, t)  # other repositories' issues
    # Links elsewhere become plain text in a code span: visible, not clickable.
    t = AUTOLINK.sub(lambda m: m.group(0) if own(m.group(1)) else f"`{m.group(1)}`", t)
    t = MD_LINK.sub(lambda m: m.group(0) if own(m.group(2)) else f"{m.group(1)} (`{m.group(2)}`)", t)
    t = LINK.sub(lambda m: m.group(0) if own(m.group(0)) else f"`{m.group(0)}`", t)
    t = EMAIL.sub(lambda m: f"`{m.group(0)}`", t)
    t = INLINE_LINK.sub(lambda m: "]" if own(m.group(1)) else "]" + ZWSP, t)
    t = REF_DEF.sub(lambda m: m.group(1) + ZWSP, t)  # no longer a definition, so `[label]` links nowhere
    if len(t) > MAX_REPLY:
        t = t[: t.rfind("\n", 0, MAX_REPLY)] if "\n" in t[:MAX_REPLY] else t[:MAX_REPLY]
        if t.count("```") % 2:
            t += "\n```"
        t += "\n\n_(The rest of this comment was cut.)_"
    return t


def publish(body: str, task: str) -> str:
    who = "at a maintainer's request" if task == "request" else "as a first response"
    note = (
        f"> [!NOTE]\n> Written by the repository's automated assistant (Claude) {who}. "
        "A maintainer will follow up: nothing here is a decision.\n\n"
    )
    return note + sanitize(body)


# Commands.


def event() -> tuple[str, dict]:
    name = os.environ["GITHUB_EVENT_NAME"]
    with open(os.environ["GITHUB_EVENT_PATH"]) as f:
        return name, json.load(f)


def output(key: str, value: str) -> None:
    path = os.environ.get("GITHUB_OUTPUT")
    if path:
        with open(path, "a") as f:
            f.write(f"{key}={value}\n")


def cmd_context(args) -> None:
    try:
        goal = target(*event(), os.environ.get("DISPATCH_NUMBER", ""))
    except Skip as e:
        print(f"skipped: {e}")
        output("ready", "false")
        return
    ctx = gather(os.environ["GITHUB_REPOSITORY"], goal)
    Path(args.out).write_text(json.dumps(ctx))
    print(f"{ctx['task']} #{ctx['number']} by {ctx['author']}")
    output("ready", "true")


def cmd_draft(args) -> None:
    ctx = json.loads(Path(args.context).read_text())
    model = os.environ.get("ASSISTANT_MODEL") or DEFAULT_MODEL
    text = draft(ctx, model)
    Path(args.out).write_text(text)
    # Base64: one line in $GITHUB_OUTPUT, whatever the comment holds.
    output("comment", base64.b64encode(text.encode()).decode())
    output("task", ctx["task"])
    print("comment written" if text else "no comment")


def cmd_post(args) -> None:
    text = base64.b64decode(os.environ.get("COMMENT_B64", "")).decode() if args.comment is None else Path(args.comment).read_text()
    if not text.strip():
        print("no comment")
        return
    task = os.environ.get("ASSISTANT_TASK", "")
    if task not in {"issue", "pull_request", "request"}:
        sys.exit(f"unexpected task {task!r}")
    goal = target(*event(), os.environ.get("DISPATCH_NUMBER", ""))  # the same event, checked again
    body = publish(text, task)
    if os.environ.get("DRY_RUN") == "true":
        summary = os.environ.get("GITHUB_STEP_SUMMARY")
        if summary:
            with open(summary, "a") as f:
                f.write(f"Not posted (dry run) on #{goal['number']}:\n\n{body}\n")
        print(body)
        return
    repo = os.environ["GITHUB_REPOSITORY"]
    posted = github(f"/repos/{repo}/issues/{goal['number']}/comments", data={"body": body})
    print(f"posted: {posted['html_url']}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("context")
    p.add_argument("--out", required=True)
    p.set_defaults(run=cmd_context)
    p = sub.add_parser("draft")
    p.add_argument("--context", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(run=cmd_draft)
    p = sub.add_parser("post")
    p.add_argument("--comment", help="file holding the comment (default: $COMMENT_B64)")
    p.set_defaults(run=cmd_post)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
