from contextlib import redirect_stderr, redirect_stdout
from email.message import Message
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

import mirror_downloads as mirror
from test_verify_release import VERIFY, release_fixture


class MirrorTests(unittest.TestCase):
    def setUp(self):
        VERIFY.OUTPUT.mkdir(parents=True, exist_ok=True)
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory(dir=VERIFY.OUTPUT)))
        self.enterContext(patch.dict(os.environ, {
            "CLOUDFLARE_ACCOUNT_ID": "1" * 32,
            "AWS_ACCESS_KEY_ID": "test",
            "AWS_SECRET_ACCESS_KEY": "test",
            "RUNNER_TEMP": str(self.directory),
        }, clear=True))
        self.enterContext(redirect_stdout(io.StringIO()))
        self.aws = self.enterContext(patch.object(subprocess, "check_output", return_value=b"{}"))
        self.source = self.enterContext(patch.object(mirror, "urlopen"))
        self.opener = self.enterContext(patch.object(mirror, "build_opener")).return_value
        self.public = self.opener.open
        self.sleep = self.enterContext(patch.object(mirror.time, "sleep"))
        self.release_for("3.0.0-beta.7")

    def release_for(self, version):
        self.tag = "v" + version
        _, manifest, assets = release_fixture(version)
        self.release = dict(tag_name=self.tag, draft=False, prerelease="-beta." in version, assets=assets)
        self.files = {}
        for item in assets:
            name = item["name"]
            data = json.dumps(manifest).encode() if name == "latest.json" else name.encode()
            item.update(size=len(data), digest="sha256:" + hashlib.sha256(data).hexdigest())
            path = self.directory / ("verified-" + name)
            path.write_bytes(data)
            self.files[name] = path
        output = self.directory / version
        VERIFY.export_installer_hashes(self.files, output)
        os.environ["VERIFIED_INSTALLERS"] = output.read_text().strip().removeprefix("installers=")
        self.source.side_effect = lambda url, timeout: io.BytesIO(self.files[url.split("/")[-1]].read_bytes())
        self.public.side_effect = self.response

    def response(self, url, timeout):
        name = url.split("/")[-1]
        data = self.files[name].read_bytes()
        response = io.BytesIO(data)
        response.status = 200
        response.headers = Message()
        response.headers["Content-Length"] = str(len(data))
        if name == "latest.json":
            response.headers["Content-Type"] = "application/json"
        else:
            response.headers["Content-Disposition"] = f'attachment; filename="{name}"'
        return response

    def sync(self):
        mirror.sync(self.tag, self.release, self.directory, upload=True)

    def test_both_channels_publish_verified_packages_before_manifests(self):
        for version in ("3.0.0-beta.8", "3.0.0"):
            with self.subTest(version=version):
                self.release_for(version)
                self.aws.reset_mock()
                self.public.reset_mock()
                self.source.reset_mock()
                self.sync()
                self.assertIn(("User-Agent", "ClipLeaf-Release-Check/1.0"), self.opener.addheaders)
                commands = [call.args[0] for call in self.aws.call_args_list]
                channels = ["beta"] if "-beta." in version else ["stable", "beta"]
                packages = 6 if "-beta." in version else 9
                self.assertEqual([cmd[2] for cmd in commands], ["list-objects-v2"] + ["put-object"] * packages
                                 + ["list-objects-v2", "put-object"] * len(channels))
                self.assertIn(self.tag + "/", commands[0])
                published = []
                for index in range(packages):
                    cmd = commands[index + 1]
                    name = Path(cmd[cmd.index("--body") + 1]).name
                    published.append(name)
                    key = self.tag + "/" + name
                    self.assertEqual(self.source.call_args_list[index].args[0], f"https://github.com/RustyPiano/ClipLeaf/releases/download/{key}")
                    self.assertEqual(self.public.call_args_list[index].args[0], f"https://download.clipleaf.app/{key}")
                    for flag, expected in {
                        "--endpoint-url": "https://" + "1" * 32 + ".r2.cloudflarestorage.com",
                        "--key": key,
                        "--bucket": "clipleaf-beta-downloads",
                        "--content-type": "application/octet-stream",
                        "--content-disposition": f'attachment; filename="{name}"',
                        "--cache-control": "public, max-age=31536000, immutable",
                        "--if-none-match": "*",
                    }.items():
                        self.assertEqual(cmd[cmd.index(flag) + 1], expected)
                    self.assertEqual(Path(cmd[cmd.index("--body") + 1]).read_bytes(), name.encode())
                self.assertCountEqual(published, [name for name in self.files if not name.endswith((".sig", ".json"))])
                for index, channel in enumerate(channels):
                    cmd = commands[packages + 2 + index * 2]
                    self.assertIn(f"updates/{channel}/latest.json", cmd)
                    self.assertIn("--if-none-match", cmd)
                    self.assertIn("no-store", cmd)
                    self.assertIn("application/json", cmd)
                    self.assertEqual(Path(cmd[cmd.index("--body") + 1]).read_bytes(), self.files["latest.json"].read_bytes())

    def test_channel_can_only_advance_from_the_verified_revision(self):
        key = "updates/beta/latest.json"
        asset = next(item for item in self.release["assets"] if item["name"] == "latest.json")
        for current, advance in [("3.0.0-beta.10", False), ("3.0.0-beta.7", False), ("3.0.0-beta.6", True)]:
            with self.subTest(current=current):
                (self.directory / "current.json").write_text(json.dumps({"version": current}))
                self.aws.reset_mock()
                self.aws.return_value = json.dumps({"Contents": [{"Key": key, "ETag": "revision"}]})
                mirror.publish_manifest("endpoint", self.tag, "beta", asset, self.directory)
                commands = [call.args[0] for call in self.aws.call_args_list]
                self.assertEqual(commands[1][2], "get-object")
                self.assertEqual(len(commands), 3 if advance else 2)
                if advance:
                    self.assertEqual(commands[-1][2], "put-object")
                    self.assertEqual(commands[-1][commands[-1].index("--if-match") + 1], "revision")

    def test_dry_run_never_accesses_storage(self):
        with patch.dict(os.environ, {"RUNNER_TEMP": str(self.directory)}, clear=True):
            self.source.side_effect = [
                io.BytesIO(json.dumps(self.release).encode()),
                *(io.BytesIO(self.files[asset["name"]].read_bytes()) for asset in mirror.installers(self.tag, self.release)),
            ]
            with patch("sys.argv", ["mirror_downloads.py", "--tag", self.tag]):
                mirror.main()
        self.assertEqual(self.source.call_count, 8)
        self.assertEqual(self.source.call_args_list[0].args[0],
                         "https://api.github.com/repos/RustyPiano/ClipLeaf/releases/tags/" + self.tag)
        self.public.assert_not_called()
        self.aws.assert_not_called()

    def test_rejects_upload_from_another_repository_before_network_access(self):
        os.environ["GITHUB_REPOSITORY"] = "other/ClipLeaf"
        with patch("sys.argv", ["mirror_downloads.py", "--tag", self.tag, "--upload"]):
            with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                mirror.main()
        self.source.assert_not_called()
        self.aws.assert_not_called()

    def test_invalid_or_unpublished_release_cannot_upload(self):
        for tag in ("beta-channel", "v3.0.0-rc.1", "v03.0.0", "v3.0.0-beta.0", "v3.0.0/other"):
            with self.assertRaises(ValueError):
                mirror.installers(tag, dict(self.release, tag_name=tag))
        for change in (dict(draft=True), dict(prerelease=False), dict(tag_name="v3.0.0")):
            with self.assertRaises(ValueError):
                mirror.sync(self.tag, dict(self.release, **change), self.directory, True)
        self.aws.assert_not_called()
        self.source.assert_not_called()

    def test_missing_duplicate_incomplete_or_changed_installers(self):
        assets = self.release["assets"]
        for invalid in (assets[0:2] + assets[3:], assets + [assets[2]]):
            with self.assertRaises(ValueError):
                mirror.installers(self.tag, dict(self.release, assets=invalid))
        for change in (dict(state="new"), dict(size=0), dict(digest=None), dict(digest="sha256:" + "f" * 64)):
            with patch.dict(assets[2], change), self.assertRaises(ValueError):
                self.sync()
        self.source.assert_not_called()
        self.aws.assert_not_called()

    def test_corrupt_last_github_download_prevents_all_writes(self):
        self.source.side_effect = lambda url, timeout: io.BytesIO(
            b"bad" if url.endswith(".AppImage") else url.split("/")[-1].encode()
        )
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            self.sync()
        self.assertEqual(self.source.call_count, 6)
        self.aws.assert_not_called()

    def test_missing_verification_or_configuration_fails_before_downloading(self):
        for key in ("VERIFIED_INSTALLERS", "CLOUDFLARE_ACCOUNT_ID", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"):
            with self.subTest(key=key), patch.dict(os.environ, {key: ""}), self.assertRaises(ValueError):
                self.sync()
        self.source.assert_not_called()
        self.aws.assert_not_called()

    def test_resume_only_missing_objects_and_never_overwrite_corruption(self):
        existing = [{"Key": self.tag + "/" + name} for name in json.loads(os.environ["VERIFIED_INSTALLERS"])]
        with patch.object(mirror, "r2", return_value=json.dumps({"Contents": existing[:3]})) as r2:
            self.sync()
            self.assertEqual(r2.call_count, 6)
            self.assertEqual(self.public.call_count, 7)
        with patch.object(mirror, "r2", return_value=json.dumps({"Contents": existing})) as r2:
            asset = mirror.installers(self.tag, self.release)[0]
            response = self.response(mirror.MIRROR + "/" + self.tag + "/" + asset["name"], 60)
            response.write(b"X")
            response.seek(0)
            self.public.side_effect = [response]
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                self.sync()
            r2.assert_called_once_with(mirror.r2_endpoint(), "list-objects-v2", "--prefix", self.tag + "/")

    def test_storage_error_stops_without_reporting_mirror_success(self):
        self.aws.side_effect = subprocess.CalledProcessError(1, "aws")
        with self.assertRaises(subprocess.CalledProcessError):
            self.sync()
        self.public.assert_not_called()

    def test_cached_404_retries_without_a_second_upload(self):
        asset = mirror.installers(self.tag, self.release)[0]
        url = mirror.MIRROR + "/" + self.tag + "/" + asset["name"]
        self.public.side_effect = [HTTPError(url, 404, "cached", {}, None), self.response(url, 60)]
        mirror.verify_mirror(self.tag, asset)
        self.sleep.assert_called_once()
        self.public.side_effect = HTTPError(url, 403, "denied", {}, None)
        with self.assertRaises(HTTPError):
            mirror.verify_mirror(self.tag, asset)
        self.sleep.assert_called_once()


if __name__ == "__main__":
    unittest.main()
