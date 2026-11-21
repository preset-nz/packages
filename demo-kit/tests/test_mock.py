import io
import subprocess
import sys
import unittest

from demokit.tools import MockHandle, Tools

# A stand-in for `mock`: answers each "show n" with "screen n", ignores "move"/"hide", exits on quit.
FAKE = (
    "import sys\n"
    "for l in sys.stdin:\n"
    "    w = l.split()\n"
    "    if w[0] == 'show': print('screen', w[1], flush=True)\n"
    "    elif w[0] == 'quit': break\n"
    "print('screen 9', flush=True)\n"  # a click the take didn't ask for, after quit is read
)


def fake() -> MockHandle:
    p = subprocess.Popen([sys.executable, "-c", FAKE], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    return MockHandle(p)


class Protocol(unittest.TestCase):
    def test_show_and_wait(self):
        m = fake()
        m.show(2)
        m.wait_screen(2, timeout=5)
        self.assertEqual(m.screen, 2)
        m.move(1, 2, 3, 4)
        m.hide()
        m.show(0)
        m.wait_screen(0, timeout=5)
        m.close()
        self.assertIsNotNone(m.proc.returncode)

    def test_earlier_screens_are_not_missed(self):
        m = fake()
        m.show(1)
        m.show(3)
        m.wait_screen(1, timeout=5)
        m.wait_screen(3, timeout=5)
        m.close()

    def test_timeout(self):
        with fake() as m:
            with self.assertRaises(TimeoutError):
                m.wait_screen(5, timeout=0.2)

    def test_ignores_other_stdout_lines(self):
        class P:
            stdin = io.StringIO()
            stdout = io.StringIO("hello\nscreen x\nscreen 4\n")

        m = MockHandle(P())
        m.wait_screen(4, timeout=5)


class Spawn(unittest.TestCase):
    def test_command_line(self):
        # Tools.mock builds the argv without launching anything real when the binary is a script.
        import pathlib, tempfile, os
        with tempfile.TemporaryDirectory() as d:
            b = pathlib.Path(d) / "mock"
            b.write_text(f"#!{sys.executable}\nimport sys\nprint('screen', len(sys.argv), flush=True)\nsys.stdin.read()\n")
            os.chmod(b, 0o755)
            with Tools(d, "x", "y").mock("/spec.json") as m:
                m.wait_screen(2, timeout=5)


if __name__ == "__main__":
    unittest.main()
