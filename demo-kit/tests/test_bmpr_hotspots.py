import json
import pathlib
import shutil
import sqlite3
import struct
import tempfile
import unittest
import zlib

from demokit.bmpr_hotspots import build_spec, png_size

REAL = pathlib.Path("/Users/georg/rhizomatic-preset/scratchpad/balsamiq/out/check.bmpr")


def png(path, w, h):
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    raw = b"".join(b"\0" + b"\0\0\0" * w for _ in range(h))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def make_bmpr(path):
    def ctl(i, t, x, y, w, h, **p):
        return {"ID": str(i), "typeID": t, "x": str(x), "y": str(y), "w": str(w), "h": str(h), "properties": p}
    a = [ctl(0, "TitleWindow", 50, 60, 200, 100), ctl(1, "Button", 70, 100, 80, 30, href={"ID": "B"}),
         ctl(2, "Label", 60, 70, 10, 10, href={"ID": "B"})]
    b = [ctl(0, "TitleWindow", 0, 0, 200, 100), ctl(1, "Button", 10, 10, 20, 20)]
    db = sqlite3.connect(path)
    db.execute("CREATE TABLE RESOURCES (ID text, ATTRIBUTES text, DATA text)")
    for rid, name, order, cs in (("B", "two", 2, b), ("A", "one", 1, a)):
        db.execute("INSERT INTO RESOURCES VALUES (?,?,?)",
                   (rid, json.dumps({"name": name, "kind": "mockup", "order": order}),
                    json.dumps({"mockup": {"controls": {"control": cs}}})))
    db.execute("INSERT INTO RESOURCES VALUES ('X', ?, 'AAAA')", (json.dumps({"name": "img", "kind": "asset"}),))
    db.commit()
    db.close()


class Spec(unittest.TestCase):
    def setUp(self):
        self.d = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.d)

    def test_synthetic_2x(self):
        make_bmpr(self.d / "t.bmpr")
        png(self.d / "one.png", 400, 200)  # 2x of the 200x100 box
        png(self.d / "two.png", 400, 200)
        s = build_spec(self.d / "t.bmpr", self.d)
        self.assertEqual([x["image"].rsplit("/", 1)[1] for x in s["screens"]], ["one.png", "two.png"])
        self.assertEqual(s["screens"][0]["hotspots"], [{"rect": [40, 80, 160, 60], "goto": 1}])  # Button only
        self.assertEqual(s["screens"][1]["hotspots"], [])
        self.assertEqual(s["frame"], [100, 100, 200, 100])
        any_ = build_spec(self.d / "t.bmpr", self.d, types=())
        self.assertEqual(len(any_["screens"][0]["hotspots"]), 2)

    def test_png_size(self):
        png(self.d / "p.png", 7, 3)
        self.assertEqual(png_size(self.d / "p.png"), (7, 3))

    def test_missing_export(self):
        make_bmpr(self.d / "t.bmpr")
        with self.assertRaises(SystemExit):
            build_spec(self.d / "t.bmpr", self.d)

    @unittest.skipUnless(REAL.exists(), "scratchpad sample not present")
    def test_real_sample(self):
        import demokit.bmpr_hotspots as h
        for w in h.wireframes(REAL):
            png(self.d / f"{w['name']}.png", 1280, 1120)  # fake 2x exports of the 640x560 dialogs
        s = build_spec(REAL, self.d, types=())
        self.assertEqual(len(s["screens"]), 7)
        self.assertEqual(s["frame"], [100, 100, 640, 560])
        links = {i: [x["goto"] for x in sc["hotspots"]] for i, sc in enumerate(s["screens"]) if sc["hotspots"]}
        self.assertEqual(links[3], [4])
        self.assertEqual(links[5], [6])
        self.assertEqual(s["screens"][5]["hotspots"][0]["rect"], [408, 168, 800, 40])  # 2x of 204,84,400,20


if __name__ == "__main__":
    unittest.main()
