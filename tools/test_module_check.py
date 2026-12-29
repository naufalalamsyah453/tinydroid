import io
import unittest
import zipfile
from module_check import inspect_zip


def check(files, meta="id=sample"):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("module.prop", meta)
        for name, data in files.items():
            z.writestr(name, data)
    return inspect_zip(buf)


class TestArchive(unittest.TestCase):
    def test_data(self):
        result = check({"system/media/example.txt": "hello", "system.prop": "debug.example=1"})
        self.assertEqual(result["review"], [])
        self.assertEqual(result["debug_keys"], ["debug.example"])
        self.assertEqual(result["data"], ["system/media/example.txt"])
        self.assertFalse(result["runtime_tested"])

    def test_dependencies(self):
        for path, reason in [("zygisk/arm64-v8a.so", "Zygisk"),
                             ("service.sh", "installer or shell script"),
                             ("sepolicy.rule", "SELinux"),
                             ("system.prop", "property outside debug/log"),
                             ("module.ko", "native or Android code")]:
            with self.subTest(path=path):
                self.assertIn(reason, check({path: "example=value"})["review"])

    def test_invalid(self):
        for path in ["../escape", "/absolute", "MODULE.PROP", "a\\b", "C:/file"]:
            with self.subTest(path=path), self.assertRaises(ValueError):
                check({path: ""})
        with self.assertRaises(ValueError):
            check({}, "id=../bad")
        with self.assertRaises(ValueError):
            check({"system.prop": "x" * 65537})


if __name__ == "__main__":
    unittest.main()
