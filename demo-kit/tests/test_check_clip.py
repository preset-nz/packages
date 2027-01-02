import unittest

try:
    import numpy as np

    import demokit.check_clip as c
except ModuleNotFoundError:  # the rest of demokit needs nothing but Python
    np = None


@unittest.skipUnless(np, "needs numpy")
class Flashes(unittest.TestCase):
    def worst(self, signal):
        return c.flashes(signal, 0.1, 0.8).max()

    def blink(self, hz, share=1.0, low=0.0, high=1.0):
        """Two seconds of a square wave over `share` of 100 pixels."""
        on = (np.arange(120) // (60 / hz / 2)) % 2
        s = np.zeros((120, 100))
        s[:, : int(100 * share)] = (low + on * (high - low))[:, None]
        return s

    def test_counts_pairs_of_swings(self):
        self.assertEqual(self.worst(self.blink(5)), 5)
        self.assertEqual(self.worst(self.blink(2)), 2)

    def test_one_cut_is_half_a_flash(self):
        s = np.zeros((120, 100))
        s[60:] = 1
        self.assertEqual(self.worst(s), 0.5)

    def test_a_fade_counts_once(self):
        self.assertEqual(self.worst(np.linspace(0, 1, 120)[:, None].repeat(100, 1)), 0.5)

    def test_a_small_patch_is_left_alone(self):
        self.assertEqual(self.worst(self.blink(5, share=0.2)), 0)

    def test_bright_on_bright_is_left_alone(self):
        self.assertEqual(self.worst(self.blink(5, low=0.85)), 0)

    def test_red(self):
        light, red = c.light_and_red(np.array([[[255, 0, 0], [255, 255, 255]]], np.uint8))
        self.assertGreater(red[0, 0], 300)
        self.assertEqual(red[0, 1], 0)
        self.assertAlmostEqual(light[0, 1], 1)


if __name__ == "__main__":
    unittest.main()
