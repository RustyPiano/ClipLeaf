import hashlib
from importlib import import_module
import io
import json
import unittest
from zipfile import ZipFile

from test_verify_release import release_fixture

windows = import_module("windows-package")


def installer_archive(names):
    data = io.BytesIO()
    files = []
    with ZipFile(data, "w") as archive:
        for name in names:
            payload = name.encode()
            archive.writestr(name, payload)
            files.append({"name": name, "size": len(payload), "sha256": hashlib.sha256(payload).hexdigest()})
        archive.writestr("manifest.json", json.dumps({"source": "commit", "files": files}))
    return data.getvalue()


class WindowsPackageTests(unittest.TestCase):
    def test_beta_requires_only_nsis_and_stable_requires_both_installers(self):
        for version in ("3.0.0-beta.12", "3.0.0"):
            with self.subTest(version=version):
                config, _, assets = release_fixture(version)
                names = [a["name"] for a in assets if a["name"].endswith((".exe", ".msi"))]
                windows.verify_archive(installer_archive(names), "commit", config)
                with self.assertRaises(SystemExit):
                    windows.verify_archive(installer_archive(names[:-1]), "commit", config)
                with self.assertRaises(SystemExit):
                    windows.verify_archive(installer_archive(names + ["extra.msi"]), "commit", config)

    def test_matching_file_count_does_not_allow_another_version(self):
        config, _, _ = release_fixture("3.0.0-beta.12")
        data = installer_archive(["ClipLeaf_3.0.0-beta.11_x64-setup.exe"])
        with self.assertRaisesRegex(SystemExit, "windows-x86_64-nsis"):
            windows.verify_archive(data, "commit", config)
