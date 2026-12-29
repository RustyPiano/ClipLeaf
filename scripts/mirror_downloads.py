import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import HTTPRedirectHandler, build_opener, urlopen

from release_formats import VERSION, platform_formats, version_key

REPO = "RustyPiano/ClipLeaf"
BUCKET = "clipleaf-beta-downloads"
MIRROR = "https://download.clipleaf.app"


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def installers(tag, release):
    if not VERSION.fullmatch(tag) or release["tag_name"] != tag:
        raise ValueError("发布标签无效或与 Release 不符")
    beta = "-beta." in tag
    if release["draft"] is not False or release["prerelease"] is not beta:
        raise ValueError("必须是对应通道的公开 Release")
    selected = []
    prefix, formats, _ = platform_formats({"productName": "ClipLeaf", "version": tag[1:]})
    patterns = [prefix + r"aarch64\.dmg", prefix + r"x64\.dmg", *formats.values(), r"latest\.json"]
    for pattern in patterns:
        matches = [item for item in release["assets"] if re.fullmatch(pattern, item["name"])]
        if len(matches) != 1:
            raise ValueError(f"发布附件缺失或重复：{pattern}")
        asset = matches[0]
        if (asset["state"] != "uploaded" or asset["size"] <= 0
                or not re.fullmatch(r"sha256:[a-f0-9]{64}", asset.get("digest") or "")):
            raise ValueError(f"发布附件不完整或缺少 SHA-256：{asset['name']}")
        selected.append(asset)
    return selected


def verify_bytes(response, asset, destination=None):
    digest = hashlib.sha256()
    size = 0
    while chunk := response.read(1024 * 1024):
        size += len(chunk)
        if size > asset["size"]:
            raise ValueError(f"安装包超出预期大小：{asset['name']}")
        digest.update(chunk)
        if destination is not None:
            destination.write(chunk)
    if size != asset["size"] or "sha256:" + digest.hexdigest() != asset["digest"]:
        raise ValueError(f"安装包大小或 SHA-256 不符：{asset['name']}")


def verify_mirror(tag, asset):
    name = asset["name"]
    url = f"{MIRROR}/{tag}/{name}"
    opener = build_opener(NoRedirect)
    opener.addheaders = [("User-Agent", "ClipLeaf-Release-Check/1.0")]
    delays = (0, 5, 15, 30, 60, 90)
    for attempt, delay in enumerate(delays, 1):
        if delay:
            time.sleep(delay)
        try:
            with opener.open(url, timeout=60) as response:
                if name == "latest.json":
                    valid = response.headers.get_content_type() == "application/json"
                else:
                    valid = (response.headers.get_filename() == name
                             and response.headers.get("Content-Length") == str(asset["size"]))
                if response.status != 200 or not valid:
                    raise ValueError(f"镜像下载响应不符：{name}")
                verify_bytes(response, asset)
                print(f"镜像验证通过：{url}", flush=True)
                return
        except HTTPError as error:
            error.close()
            if error.code not in (404, 429, 500, 502, 503, 504) or attempt == len(delays):
                raise
            print(f"等待镜像可用：{name} HTTP {error.code}", flush=True)


def r2_endpoint():
    account = os.environ.get("CLOUDFLARE_ACCOUNT_ID", "")
    if not re.fullmatch("[a-f0-9]{32}", account) or not all(
        os.environ.get(key) for key in ("AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY")
    ):
        raise ValueError("未配置 CLOUDFLARE_ACCOUNT_ID 或 R2 访问密钥")
    return f"https://{account}.r2.cloudflarestorage.com"


def r2(endpoint, operation, *args):
    return subprocess.check_output([
        "aws", "s3api", operation, "--endpoint-url", endpoint, "--region", "auto",
        "--bucket", BUCKET, "--output", "json", "--no-cli-pager", *args,
    ], env={**os.environ, "AWS_REQUEST_CHECKSUM_CALCULATION": "when_required"})


def publish_manifest(endpoint, tag, channel, asset, directory):
    prefix = f"updates/{channel}"
    key = f"{prefix}/latest.json"
    listing = json.loads(r2(endpoint, "list-objects-v2", "--prefix", key))
    condition = ("--if-none-match", "*")
    for item in listing.get("Contents", []):
        if item["Key"] != key:
            continue
        condition = ("--if-match", item["ETag"])
        current = directory / "current.json"
        r2(endpoint, "get-object", "--key", key, *condition, str(current))
        version = json.loads(current.read_bytes())["version"].removeprefix("v")
        if version_key("v" + version) > version_key(tag):
            print(f"保留较新的 {channel} 清单：{version}", flush=True)
            return
        if "v" + version == tag:
            verify_mirror(prefix, asset)
            return
    r2(endpoint, "put-object", "--key", key, "--body", str(directory / asset["name"]),
       *condition, "--content-type", "application/json", "--cache-control", "no-store")
    verify_mirror(prefix, asset)


def sync(tag, release, directory, upload=False):
    files = installers(tag, release)
    if upload:
        verified = json.loads(os.environ.get("VERIFIED_INSTALLERS") or "{}")
        if verified != {asset["name"]: asset["digest"] for asset in files}:
            raise ValueError("当前附件与公开发布校验时的安装包不一致")
        endpoint = r2_endpoint()
    base = f"https://github.com/{REPO}/releases/download/{tag}"
    for asset in files:
        name = asset["name"]
        with urlopen(f"{base}/{name}", timeout=60) as response, (directory / name).open("wb") as output:
            verify_bytes(response, asset, output)
        print(f"GitHub 验证通过：{name}", flush=True)
    if not upload:
        return

    manifest = next(asset for asset in files if asset["name"] == "latest.json")
    files.remove(manifest)
    version = json.loads((directory / manifest["name"]).read_bytes())["version"]
    if "v" + version.removeprefix("v") != tag:
        raise ValueError("更新清单版本与标签不符")

    # 直接查 R2，避免上传前通过下载域名查询而缓存 404。
    listing = json.loads(r2(endpoint, "list-objects-v2", "--prefix", tag + "/"))
    existing = {item["Key"] for item in listing.get("Contents", [])}
    for asset in files:
        name = asset["name"]
        key = f"{tag}/{name}"
        if key in existing:
            print(f"跳过已有对象：{key}", flush=True)
            continue
        r2(endpoint, "put-object", "--key", key, "--body", str(directory / name),
           "--if-none-match", "*", "--content-type", "application/octet-stream",
           "--content-disposition", f'attachment; filename="{name}"',
           "--cache-control", "public, max-age=31536000, immutable")
        print(f"已上传：{key}", flush=True)
    for asset in files:
        verify_mirror(tag, asset)
    if not release["prerelease"]:
        publish_manifest(endpoint, tag, "stable", manifest, directory)
    publish_manifest(endpoint, tag, "beta", manifest, directory)


def main():
    parser = argparse.ArgumentParser(description="校验指定的公开 Release，默认只读")
    parser.add_argument("--tag", required=True)
    parser.add_argument("--upload", action="store_true", help="补齐 R2 中缺少的安装包并验证公开下载")
    args = parser.parse_args()
    if not VERSION.fullmatch(args.tag):
        parser.error("请指定 vX.Y.Z 或 vX.Y.Z-beta.N")
    if args.upload and os.environ.get("GITHUB_REPOSITORY") != REPO:
        parser.error("自动上传仅适用于 ClipLeaf 发布仓库")
    with urlopen(f"https://api.github.com/repos/{REPO}/releases/tags/{args.tag}", timeout=30) as response:
        release = json.load(response)
    root = Path(os.environ.get("RUNNER_TEMP") or Path(__file__).resolve().parents[1] / "test-results")
    root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        sync(args.tag, release, Path(tmp), args.upload)


if __name__ == "__main__":
    main()
