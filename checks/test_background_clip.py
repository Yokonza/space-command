"""Review 11 #13, review 12 #7, review 14 #5: the background benchmark gives the person's whole clipboard back,
also after a crash or while another program holds it. python -I checks/test_background_clip.py
Fakes only: the real clipboard is never touched."""
import ctypes, json, sys, tempfile, unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import background  # noqa: E402

PNG = 0xC0A1  # a registered format: its number is only good until a restart
ORIGINAL = {13: (None, "the person's text\0".encode("utf-16-le")), 15: (None, b"\x14\0\0\0C:\\a.txt\0\0"),
            8: (None, b"\x28\0\0\0fake-dib-bytes"), PNG: ("PNG", b"\x89PNG fake"), 2: (None, b"")}


class Fake:
    """user32 and kernel32 over a dict {format: (name, bytes)}; handles are the formats' buffers."""

    def __init__(self, board, busy=False):
        self.board, self.busy, self.bufs, self.names = board, busy, {}, {}
        self.fail, self.last_error = None, 0

    def OpenClipboard(self, _):
        return not self.busy

    def CloseClipboard(self):
        pass

    def EmptyClipboard(self):
        if self.fail == "empty":
            return 0
        self.board.clear()
        return 1

    def EnumClipboardFormats(self, f):
        fs = sorted(self.board)
        return fs[fs.index(f) + 1] if f and fs.index(f) + 1 < len(fs) else (0 if f else fs[0])

    def GetClipboardData(self, f):
        if self.fail == "get":
            return 0
        if self.fail == "get_none":
            return None
        b = self.bufs[f] = ctypes.create_string_buffer(self.board[f][1], len(self.board[f][1]))
        return ctypes.addressof(b)

    def GetClipboardFormatNameW(self, f, out, n):
        out.value = self.board[f][0] or ""
        return len(out.value)

    def RegisterClipboardFormatW(self, name):
        return self.names.setdefault(name, 0xC100 + len(self.names))

    def SetClipboardData(self, f, h):
        if self.fail == "set":
            return 0
        self.board[f] = (next((n for n, v in self.names.items() if v == f), None), self.bufs.pop(h).raw)
        return 1

    def GlobalLock(self, h):
        return 0 if self.fail == "lock" else h

    def GlobalUnlock(self, h):
        self.last_error = 5 if self.fail == "unlock" else 0
        return 0

    def SetLastError(self, error):
        self.last_error = error

    def GetLastError(self):
        return self.last_error

    def GlobalSize(self, h):
        return next(len(b) for b in self.bufs.values() if ctypes.addressof(b) == h)

    def GlobalAlloc(self, _, n):
        if self.fail == "alloc":
            return 0
        b = ctypes.create_string_buffer(n)
        self.bufs[ctypes.addressof(b)] = b
        return ctypes.addressof(b)


class Clip(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.saved = Path(self.tmp.name) / "clip.json"
        self.board = dict(ORIGINAL)
        self.f = Fake(self.board)
        self.get = lambda: background.clip_get(self.f, self.f, None)
        self.put = lambda d, wait=0: background.clip_put(d, self.f, self.f, None, wait)

    def tearDown(self):
        self.tmp.cleanup()

    def back(self):
        """The board as it reads after a restart: registered formats by name."""
        return {(n or f): b for f, (n, b) in self.board.items() if f != 2}

    def test_every_format_given_back(self):
        background.keep_clip(self.saved, self.get, self.put)
        self.assertTrue(self.saved.exists())  # on disk before the run changes it
        self.board.clear()
        self.board[13] = (None, b"m\0\0\0")
        background.give_back_clip(self.saved, self.put)
        self.assertEqual(self.back(), {13: ORIGINAL[13][1], 15: ORIGINAL[15][1], 8: ORIGINAL[8][1], "PNG": ORIGINAL[PNG][1]})
        self.assertFalse(self.saved.exists())

    def test_after_crash(self):
        background.keep_clip(self.saved, self.get, self.put)
        self.board.clear()  # the run dies here
        self.board[13] = (None, b"m\0\0\0")
        background.keep_clip(self.saved, self.get, self.put)  # next start
        self.assertIn(15, self.board)  # put back first, and the copy is not replaced by the marker
        self.assertTrue(self.saved.exists())

    def test_busy_keeps_the_disk_copy(self):
        background.keep_clip(self.saved, self.get, self.put)
        self.f.busy = True
        background.give_back_clip(self.saved, self.put)
        self.assertTrue(self.saved.exists(), "the only copy of the clipboard was deleted")
        with self.assertRaises(OSError):
            background.keep_clip(self.saved, self.get, self.put)  # next start, still busy: not starting
        self.f.busy = False
        background.keep_clip(self.saved, self.get, self.put)
        self.assertIn(15, self.board)

    def test_failed_put_back_keeps_the_disk_copy(self):
        for mode in ("open", "empty", "set"):
            with self.subTest(mode):
                board, saved = dict(ORIGINAL), Path(self.tmp.name) / f"{mode}.json"
                f = Fake(board)
                get = lambda: background.clip_get(f, f, None)
                results = []
                def put(d, wait=0):
                    result = background.clip_put(d, f, f, None, wait)
                    results.append(result)
                    return result
                background.keep_clip(saved, get, put)
                f.busy, f.fail = mode == "open", mode
                background.give_back_clip(saved, put)
                self.assertEqual(results, [False])
                self.assertTrue(saved.exists(), "a failed put-back deleted the only clipboard copy")
                f.busy, f.fail = False, None
                background.give_back_clip(saved, put)
                self.assertEqual(results, [False, True])
                self.assertFalse(saved.exists())

    def test_failed_backup_is_incomplete_and_does_not_start(self):
        for mode in ("get", "get_none", "lock"):
            with self.subTest(mode):
                board, saved = dict(ORIGINAL), Path(self.tmp.name) / f"backup-{mode}.json"
                f = Fake(board)
                f.fail = mode
                with self.assertRaisesRegex(OSError, "backup incomplete"):
                    background.keep_clip(saved, lambda: background.clip_get(f, f, None))
                self.assertFalse(saved.exists())
                self.assertEqual(board, ORIGINAL)

    def test_failed_restore_lock_keeps_the_disk_copy(self):
        background.keep_clip(self.saved, self.get, self.put)
        self.board.clear()
        self.board[13] = (None, b"m\0\0\0")
        self.f.fail = "lock"
        with mock.patch.object(background.ctypes, "memmove") as move:
            background.give_back_clip(self.saved, self.put)
        move.assert_not_called()
        self.assertTrue(self.saved.exists())

    def test_marker_writer_checks_calls(self):
        for mode in ("open", "empty", "alloc", "lock", "unlock", "set"):
            with self.subTest(mode):
                f = Fake(dict(ORIGINAL), busy=mode == "open")
                f.fail = mode
                with (mock.patch.object(background, "u", f), mock.patch.object(background, "k", f),
                      mock.patch.object(background.time, "sleep"), mock.patch.object(background.ctypes, "memmove")):
                    with self.assertRaisesRegex(OSError, "clipboard marker"):
                        background.clipboard("marker")

    def test_old_copy_on_disk(self):
        self.saved.write_text(json.dumps({"text": "old", "dib": "2800"}), encoding="utf-8")
        background.keep_clip(self.saved, self.get, self.put)
        self.assertEqual(self.back(), {13: "old\0".encode("utf-16-le"), 8: b"\x28\0"})

    def test_empty_clipboard(self):
        self.board.clear()
        self.f.EnumClipboardFormats = lambda f: 0
        background.keep_clip(self.saved, self.get, self.put)
        self.board[13] = (None, b"m\0\0\0")
        background.give_back_clip(self.saved, self.put)
        self.assertEqual(self.board, {})


if __name__ == "__main__":
    unittest.main()
