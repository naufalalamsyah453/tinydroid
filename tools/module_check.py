"""Inspect module ZIPs without installing, extracting or executing their contents."""
import json
import re
import sys
from zipfile import ZipFile, BadZipFile


def inspect_zip(path):
    with ZipFile(path) as archive:
        entries = archive.infolist()
        if len(entries) > 4096:
            raise ValueError("too many entries")
        names = set()
        reasons = set()
        props = []
        data = []
        for entry in entries:
            name = entry.filename.rstrip("/")
            if (not name or "\\" in name or ":" in name or
                    any(p in ("", ".", "..") for p in name.split("/")) or
                    name.lower() in names or entry.flag_bits & 1 or
                    (entry.external_attr >> 16) & 0o170000 == 0o120000):
                raise ValueError("unsafe, encrypted or duplicate entry")
            names.add(name.lower())
            if entry.is_dir():
                continue
            if name in ("module.prop", "system.prop"):
                continue
            if name.startswith("zygisk/"):
                reasons.add("Zygisk")
            elif name.endswith(".sh") or name.startswith("META-INF/"):
                reasons.add("installer or shell script")
            elif name == "sepolicy.rule":
                reasons.add("SELinux")
            elif name.endswith((".so", ".ko", ".dex", ".apk")):
                reasons.add("native or Android code")
            elif name.startswith(("system/fonts/", "system/media/")):
                data.append(name)
            elif name not in ("README.md", "LICENSE"):
                reasons.add("unclassified payload")

        def fields(name):
            if archive.getinfo(name).file_size > 65536:
                raise ValueError("oversized metadata")
            for line in archive.read(name).decode("utf-8-sig").splitlines():
                if not line.strip() or line.lstrip().startswith("#"):
                    continue
                key, sep, value = line.partition("=")
                if not sep or not key.strip():
                    raise ValueError("invalid metadata")
                yield key.strip(), value.strip()

        module = dict(fields("module.prop"))
        if not re.fullmatch(r"[A-Za-z][A-Za-z0-9._-]*", module.get("id", "")):
            raise ValueError("invalid module id")
        if "system.prop" in names:
            for key, _ in fields("system.prop"):
                if key.startswith(("debug.", "log.")):
                    props.append(key)
                else:
                    reasons.add("property outside debug/log")
        return dict(id=module["id"], data=data, debug_keys=props,
                    review=sorted(reasons), runtime_tested=False)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("usage: python3 tools/module_check.py MODULE.zip ...")
    status = 0
    for path in sys.argv[1:]:
        try:
            result = inspect_zip(path)
            print(json.dumps(result))
            if result["review"]:
                status = max(status, 1)
        except (BadZipFile, OSError, ValueError, KeyError, RuntimeError) as error:
            print(json.dumps({"error": str(error)}))
            status = 2
    sys.exit(status)
