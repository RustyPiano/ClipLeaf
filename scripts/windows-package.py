import argparse
import base64
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import time
from urllib.parse import quote
from zipfile import ZipFile

from release_formats import platform_formats

REPO = os.environ.get("GITHUB_REPOSITORY", "RustyPiano/ClipLeaf")
PACKAGE = ".github/workflows/windows-package.yml"
GATEWAY = ".github/workflows/release-cache.yml"


def api(path, body=None):
    args = ["gh", "api", "--hostname", "github.com", "repos/" + REPO + "/" + path]
    if body is not None:
        args.extend(["--method", "POST", "--input", "-"])
    return json.loads(subprocess.check_output(args, input=json.dumps(body).encode() if body else None))


def find_package(sha):
    name = "clipleaf-windows-x64-" + sha
    for item in api("actions/artifacts?per_page=100&name=" + name)["artifacts"]:
        source = item.get("workflow_run")
        if (not source or item["name"] != name or item["expired"] or source["head_sha"] != sha
                or source["head_repository_id"] != source["repository_id"]):
            continue
        run = api(f"actions/runs/{source['id']}")
        if run["path"] in (PACKAGE, GATEWAY) and run["conclusion"] == "success":
            return item
    return None


def build_package(ref, sha):
    runs = api("actions/runs?per_page=100&head_sha=" + sha)["workflow_runs"]
    run = next((r for r in runs if r["status"] != "completed" and
                (r["path"] == PACKAGE or (r["path"] == GATEWAY and r["display_title"] == "Windows installers " + sha))), None)
    if run:
        run_id = run["id"]
    else:
        response = api("actions/workflows/release-cache.yml/dispatches", {
            "ref": ref, "inputs": {"windows_sha": sha}, "return_run_details": True,
        })
        run_id = response["workflow_run_id"]
    print(f"https://github.com/{REPO}/actions/runs/{run_id}", file=sys.stderr, flush=True)
    while True:
        run = api(f"actions/runs/{run_id}")
        if run["head_sha"] != sha:
            raise SystemExit("远端分支已更新，请重新请求该分支的安装包。")
        if run["status"] == "completed":
            if run["conclusion"] != "success":
                raise SystemExit(f"Windows 构建结束，状态为 {run['conclusion']}。")
            break
        time.sleep(3)
    item = find_package(sha)
    if not item:
        raise SystemExit("构建结束后没有找到该提交的 Windows 安装包。")
    return item


def verify(item, sha):
    data = subprocess.check_output(["gh", "api", "--hostname", "github.com",
                                   f"repos/{REPO}/actions/artifacts/{item['id']}/zip"])
    if "sha256:" + hashlib.sha256(data).hexdigest() != item["digest"]:
        raise SystemExit("GitHub 工件校验失败。")
    source = api(f"contents/src-tauri/tauri.conf.json?ref={sha}")
    config = json.loads(base64.b64decode(source["content"]))
    verify_archive(data, sha, config)


def verify_archive(data, sha, config):
    _, patterns, defaults = platform_formats(config)
    expected = defaults["windows-x86_64"]
    with ZipFile(io.BytesIO(data)) as archive:
        manifest = json.loads(archive.read("manifest.json").decode("utf-8-sig"))
        files = manifest["files"]
        names = [f["name"] for f in files]
        if (manifest["source"] != sha or len(names) != len(expected)
                or sorted(archive.namelist()) != sorted(["manifest.json"] + names)):
            raise SystemExit("提交或安装包清单不匹配。")
        for platform in expected:
            if not any(re.fullmatch(patterns[platform], name) for name in names):
                raise SystemExit(f"缺少 {config['version']} 的 {platform} 安装包。")
        for f in files:
            payload = archive.read(f["name"])
            if len(payload) != f["size"] or hashlib.sha256(payload).hexdigest() != f["sha256"].lower():
                raise SystemExit(f"{f['name']} 校验失败。")


def main():
    parser = argparse.ArgumentParser(description="获取指定远端分支或标签的 Windows 测试安装包。")
    parser.add_argument("ref", nargs="?", default="main")
    parser.add_argument("--verify", action="store_true", help="在内存中下载并校验安装包，正式版还会校验 MSI")
    parser.add_argument("--lookup-sha", help=argparse.SUPPRESS)
    args = parser.parse_args()
    sha = args.lookup_sha or api("commits/" + quote(args.ref, safe=""))["sha"]
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        parser.error("需要完整的 Git 提交 SHA。")
    item = find_package(sha)
    if not item:
        if args.lookup_sha:
            return
        item = build_package(args.ref, sha)
    if args.verify:
        verify(item, sha)
    print(f"https://github.com/{REPO}/actions/runs/{item['workflow_run']['id']}/artifacts/{item['id']}")


if __name__ == "__main__":
    main()
