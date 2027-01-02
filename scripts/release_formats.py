import re

VERSION = re.compile(r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-beta\.([1-9][0-9]*))?")


def version_key(tag):
    match = VERSION.fullmatch(tag)
    if not match:
        raise ValueError(f"标签必须为 vX.Y.Z 或 vX.Y.Z-beta.N：{tag}")
    major, minor, patch, beta = match.groups()
    return int(major), int(minor), int(patch), beta is None, int(beta or 0)


def platform_formats(config):
    version = config["version"]
    product = re.escape(config["productName"])
    prefix = rf"{product}_{re.escape(version)}_"
    patterns = {
        "darwin-aarch64-app": prefix + r"(?:aarch64|arm64)\.app\.tar\.gz",
        "darwin-x86_64-app": prefix + r"(?:x64|x86_64)\.app\.tar\.gz",
        "windows-x86_64-nsis": prefix + r"(?:x64|x86_64)-setup\.exe",
        "linux-x86_64-appimage": prefix + r"(?:amd64|x86_64)\.AppImage",
    }
    defaults = {
        "darwin-aarch64": ("darwin-aarch64-app",),
        "darwin-x86_64": ("darwin-x86_64-app",),
        "windows-x86_64": ("windows-x86_64-nsis",),
        "linux-x86_64": ("linux-x86_64-appimage",),
    }
    if "-beta." not in version:
        patterns["windows-x86_64-msi"] = prefix + r"(?:x64|x86_64)(?:_[A-Za-z0-9-]+)?\.msi"
        patterns["linux-x86_64-deb"] = prefix + r"(?:amd64|x86_64)\.deb"
        patterns["linux-x86_64-rpm"] = rf"{product}-{re.escape(version)}-[0-9]+\.x86_64\.rpm"
        defaults["windows-x86_64"] = ("windows-x86_64-msi", "windows-x86_64-nsis")
    return prefix, patterns, defaults
