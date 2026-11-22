import dataclasses
import unittest

import demokit.edit as e

ONE = [(10.0, 22.0, "thinking")]
TWO = [(10.0, 22.0, "cooking"), (40.0, 52.0, "")]


class At(unittest.TestCase):
    def test_no_waits(self):
        self.assertEqual(e.at([], 6, 33.0), 33.0)

    def test_one_wait(self):
        self.assertEqual(e.at(ONE, 6, 5.0), 5.0)
        self.assertEqual(e.at(ONE, 6, 10.0), 10.0)
        self.assertAlmostEqual(e.at(ONE, 6, 16.0), 11.0)  # half way in: 1 s of 2
        self.assertAlmostEqual(e.at(ONE, 6, 22.0), 12.0)
        self.assertAlmostEqual(e.at(ONE, 6, 30.0), 20.0)  # 12 s become 2: 10 s off

    def test_two_waits(self):
        self.assertAlmostEqual(e.at(TWO, 6, 30.0), 20.0)
        self.assertAlmostEqual(e.at(TWO, 6, 46.0), 31.0)  # 10 s off, then 6 s of the second at 6x
        self.assertAlmostEqual(e.at(TWO, 6, 60.0), 60.0 - 20.0)


class Plates(unittest.TestCase):
    def test_wait_plates_and_captions(self):
        caps = [(5.0, "a", 1.8), (15.0, "inside", 1.8), (30.0, "b", 1.0)]
        got = e.plates(TWO, caps, 6)
        self.assertEqual([p[0] for p in got], ["▶▶ 6×  cooking", "▶▶ 6×", "a", "b"])
        self.assertAlmostEqual(got[0][1], 10.0)
        self.assertAlmostEqual(got[0][2], 12.0)
        self.assertAlmostEqual(got[1][1], 30.0)
        self.assertEqual(got[2][1:], (5.0, 6.8))
        self.assertAlmostEqual(got[3][1], 20.0)
        self.assertAlmostEqual(got[3][2], 21.0)

    def test_none(self):
        self.assertEqual(e.plates([], [], 6), [])


class Chapters(unittest.TestCase):
    def test_marks_and_text(self):
        marks = e.chapter_marks(ONE, [(0.0, "Start"), (30.0, "End")], 6)
        self.assertEqual([m[1] for m in marks], ["Start", "thinking, at 6×", "End"])
        self.assertAlmostEqual(marks[2][0], 20.0)
        text = e.chapters_text(marks, 40.0)
        self.assertTrue(text.startswith(";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=10000\ntitle=Start\n"))
        self.assertIn("START=20000\nEND=40000\ntitle=End\n", text)

    def test_empty_label(self):
        self.assertEqual(e.chapter_marks([(1.0, 7.0, "")], [], 6)[0][1], "At 6×")


class Graph(unittest.TestCase):
    def graph(self, waits, audio):
        shown = e.plates(waits, [(3.0, "cap", 1.0)], 6)
        return e.filter_graph(waits, 6, audio, shown)

    def test_audio_on(self):
        g = self.graph(TWO, True)
        self.assertIn("[0:a]", g)
        self.assertIn("concat=n=5:v=1:a=1[vc][a]", g)
        self.assertEqual(g.count("atempo=2,atempo=3"), 2)
        self.assertIn("[0:v]trim=10.000:22.000,setpts=(PTS-STARTPTS)/6[v1]", g)
        self.assertIn("[0:v]trim=52.000,setpts=PTS-STARTPTS[v4]", g)

    def test_audio_off(self):
        g = self.graph(TWO, False)
        self.assertNotIn("[0:a]", g)
        self.assertNotIn("[a]", g)
        self.assertIn("concat=n=5:v=1:a=0[vc]", g)

    def test_no_waits(self):
        g = e.filter_graph([], 6, True, [])
        self.assertIn("concat=n=1:v=1:a=1[vc][a]", g)
        self.assertIn("[vc][1:v]overlay=x=80", g)  # the mark is input 1
        self.assertTrue(g.endswith("[v]"))

    def test_end_still(self):
        shown = e.plates(ONE, [], 6)
        plain = e.filter_graph(ONE, 6, True, shown)
        g = e.filter_graph(ONE, 6, True, shown, [("end.png", 3)], (3840, 2400))
        self.assertIn("concat=n=4:v=1:a=1", g)  # three segments and the still
        self.assertIn("concat=n=3:v=1:a=1", plain)
        self.assertIn("[v2][a2][vS0][aS0]concat", g)
        self.assertIn("[3:v]scale=2688:1680", g)  # one plate, the mark, then the still at 70%
        self.assertIn("anullsrc", g)
        silent = e.filter_graph(ONE, 6, False, shown, [("end.png", 3)], (3840, 2400))
        self.assertNotIn("anullsrc", silent)
        self.assertIn("[v2][vS0]concat=n=4:v=1:a=0", silent)
        two = e.filter_graph(ONE, 6, False, shown, [("map.png", 3), ("key.png", 3)], (3840, 2400))
        self.assertIn("[4:v]scale=", two)
        self.assertIn("[v2][vS0][vS1]concat=n=5:v=1:a=0", two)

    def test_plate_inputs(self):
        shown = e.plates(ONE, [(3.0, "cap", 1.0), (4.0, "cap", 1.0)], 6)
        self.assertEqual(e.plate_texts(shown), ["▶▶ 6×  thinking", "cap"])
        g = e.filter_graph(ONE, 6, True, shown)
        self.assertIn("[3:v]overlay=x=80", g)  # two plates, then the mark


class Join(unittest.TestCase):
    STUDIO = e.CardStyle(background="f2ede6", ink="111010", plate="-", font="Anton-Regular", size=150,
                         tracking=0.08, uppercase=True, meta_ink="2b7c76", meta_size=30,
                         accents=("00aeef", "ec008c", "fff200"), mark=False)
    TITLE = e.Card("Generated parts", 3, meta="OBLIQUE · PRESET.NZ", style=STUDIO)
    PAUSE = e.Card("Real: in Oblique", 2.5)
    END = e.Card(seconds=4, image="page.png", chapter="The finished page")

    def parts(self):
        return [self.TITLE, self.PAUSE, "shot-1-edit.mp4", "shot-2-edit.mp4", self.END]

    def test_marks(self):
        own = [[], [], [(0.0, "Paper")], [(0.0, "Skull"), (5.0, "Posing, at 6×")], []]
        marks = e.join_marks(self.parts(), [3, 2.5, 10.0, 20.0, 4], own)
        self.assertEqual(marks, [(0.0, "Generated parts"), (3.0, "Real: in Oblique"), (5.5, "Paper"),
                                 (15.5, "Skull"), (20.5, "Posing, at 6×"), (35.5, "The finished page")])

    def test_untitled_card_has_no_chapter(self):
        marks = e.join_marks([e.Card(seconds=2), "a.mp4"], [2, 5.0], [[], [(0.0, "A")]])
        self.assertEqual(marks, [(2.0, "A")])

    def test_inputs(self):
        # shots 0 and 1; the title's line 2 and meta 3; the pause's line 4; the end's picture 5
        self.assertEqual(e.card_inputs(self.parts()), [
            {"line": 2, "meta": 3, "image": None, "shadows": []},
            {"line": 4, "meta": None, "image": None, "shadows": []},
            {"line": None, "meta": None, "image": 5, "shadows": []},
        ])

    PRINT = dataclasses.replace(STUDIO, shadows=(("715891", 5, 4), ("5a6a8f", -3, -2)), marks=True,
                                frame=("111010", "715891"))

    def test_shadow_inputs_follow_the_card(self):
        # the shot 0; the title's line 1 and meta 2, then its two shadows 3 and 4
        parts = ["a.mp4", e.Card("Generated parts", 3, meta="M", style=self.PRINT)]
        self.assertEqual(e.card_inputs(parts), [
            {"line": 1, "meta": 2, "image": None, "shadows": [3, 4]}])
        g = e.join_graph(parts, (1920, 1200), layouts=[{"line": (100, 200), "meta": (100, 400)}])
        self.assertLess(g.index("[3:v]overlay=x=105:y=204"), g.index("[1:v]overlay=x=100:y=200"))

    def test_fill_card_is_the_frame(self):
        card = e.Card(seconds=3, image="card.png", fill=True)
        self.assertEqual(e.card_layout(card, (1920, 1200), None, None, (1920, 1200)),
                         {"image": (0, 0, 1920, 1200)})

    def test_html_card_page(self):
        import demokit.htmlcard as hc
        look = hc.Look(__file__, __file__)  # any file stands in for a font here
        page = hc.page(look, (1920, 1200), ["Generated", "parts"], "OBLIQUE · PRESET.NZ")
        self.assertIn('<span data-word="parts">parts</span>', page)
        self.assertNotIn("{{", page)

    def test_print_marks(self):
        card = e.Card("T", 3, style=self.PRINT)
        boxes = e.print_marks(card, (1920, 1200), {"line": (0, 0)})
        self.assertEqual(len(boxes), 10)  # four crosshairs of two bars, the double rule
        self.assertIn((30, 55, 52, 2, "111010"), boxes)
        self.assertEqual(e.print_marks(card, (1920, 1200), {"image": (0, 0, 10, 10)})[8:], [])

    def test_picture_frames(self):
        card = e.Card(seconds=3, image="p.png", style=self.PRINT)
        self.assertEqual(e.picture_frames(card, {"image": (100, 100, 400, 300)}), [
            (86, 86, 428, 328, "111010", 3), (98, 98, 428, 328, "715891", 3)])
        self.assertEqual(e.picture_frames(card, {}), [])

    def test_layout_stack(self):
        lay = e.card_layout(self.TITLE, (1920, 1200), (1160, 220), (420, 40), None)
        # line, gap 42, rule 6, gap 36, meta: 344 px, centred
        self.assertEqual(lay["line"], (380, 428))
        self.assertEqual([r[:2] for r in lay["rule"]], [(886, 690), (938, 690), (990, 690)])
        self.assertEqual(lay["rule"][1][4], "ec008c")
        self.assertEqual(lay["meta"], (750, 732))
        self.assertNotIn("image", lay)

    def test_layout_picture(self):
        lay = e.card_layout(self.END, (1920, 1200), None, None, (2464, 1540))
        self.assertEqual(lay["image"], (288, 180, 1344, 840))  # 70% of the frame
        with_meta = e.card_layout(e.Card(image="p.png", meta="m"), (1920, 1200), None, (400, 40), (2464, 1540))
        x, y, w, h = with_meta["image"]
        self.assertEqual(h, 740)  # 840 less the meta line and its gap
        self.assertEqual(with_meta["meta"], ((1920 - 400) // 2, y + h + 60))

    def test_no_rule_without_both_lines(self):
        lay = e.card_layout(e.Card("x", style=self.STUDIO), (1920, 1200), (300, 200), None, None)
        self.assertNotIn("rule", lay)
        self.assertEqual(lay["line"], (810, 500))

    def test_graph(self):
        parts = self.parts()
        lays = [e.card_layout(self.TITLE, (1920, 1200), (1160, 220), (420, 40), None),
                e.card_layout(self.PAUSE, (1920, 1200), (600, 96), None, None),
                e.card_layout(self.END, (1920, 1200), None, None, (2464, 1540))]
        g = e.join_graph(parts, (1920, 1200), layouts=lays)
        self.assertIn("[0:v]scale=1920:1200:force_original_aspect_ratio=decrease", g)
        self.assertIn("color=c=0xf2ede6:s=1920x1200:r=60:d=3[bg0]", g)
        self.assertIn("[bg0][2:v]overlay=x=380:y=428[cl0]", g)
        self.assertIn("[cl0][3:v]overlay=x=750:y=732[cm0]", g)
        self.assertIn("[cm0]null,drawbox=x=886:y=690:w=44:h=6:color=0x00aeef:t=fill", g)
        # the mark (input 6) only on the cards that show it: the pause and the end
        self.assertIn("[6:v]scale=trunc(iw/4)*2:trunc(ih/4)*2,split=2[mk1][mk2]", g)
        self.assertIn("color=c=0x1a1a1a:s=1920x1200:r=60:d=2.5[bg1]", g)
        self.assertIn("[5:v]scale=1344:840[im4]", g)
        self.assertIn("[bg4][im4]overlay=x=288:y=180[ci4]", g)
        self.assertIn("trim=duration=4,setpts=PTS-STARTPTS[p4]", g)
        self.assertTrue(g.endswith("[p0][p1][p2][p3][p4]concat=n=5:v=1:a=0[v]"))
        self.assertNotIn("anullsrc", g)

    def test_graph_sound(self):
        parts = [self.PAUSE, "a.mp4", "b.mp4"]
        g = e.join_graph(parts, (1920, 1200), audio=[False, True, False], durations=[2.5, 10.0, 7.25])
        self.assertIn("[0:a]aresample=48000", g)
        self.assertIn("anullsrc=r=48000:cl=stereo,atrim=duration=2.5,asetpts=PTS-STARTPTS[q0]", g)
        self.assertIn("anullsrc=r=48000:cl=stereo,atrim=duration=7.250,asetpts=PTS-STARTPTS[q2]", g)
        self.assertTrue(g.endswith("[p0][q0][p1][q1][p2][q2]concat=n=3:v=1:a=1[v][a]"))
        with self.assertRaises(ValueError):
            e.join_graph(parts, (1920, 1200), audio=[False, True, False])

    def test_style_from_dict(self):
        st = e.CardStyle.from_dict({"font_file": "~/fonts/Anton.ttf", "accents": ["00aeef"], "mark": False})
        self.assertTrue(st.font_file.endswith("/fonts/Anton.ttf") and not st.font_file.startswith("~"))
        self.assertEqual(st.accents, ("00aeef",))
        self.assertEqual(e.CardStyle.from_dict(None), e.CardStyle())


if __name__ == "__main__":
    unittest.main()
