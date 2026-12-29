"""Offline regression tests for the Xvfb captures and Windows reader session."""

import struct
import unittest
from unittest.mock import Mock, patch, call

from tools.assistive import narrator_session, xwd
from tools.assistive.png import png


class TrialThree(unittest.TestCase):
    def test_xwd_different_pixel_sizes_and_padding(self):
        expected = png(1, 2, bytes([1, 2, 3, 0, 4, 5, 6, 0]))
        for bits, order, pixels in [(24, 0, [1, 2, 3, 255, 4, 5, 6, 255]),
                                    (24, 1, [3, 2, 1, 255, 6, 5, 4, 255]),
                                    (32, 1, [0, 3, 2, 1, 0, 6, 5, 4]),
                                    (32, 0, [1, 2, 3, 0, 4, 5, 6, 0])]:
            header = [101, 7, 2, 24, 1, 2, 0, order, 32, order, 32, bits, 4, 4,
                      0xff0000, 0xff00, 0xff, 8, 256, 1, 1, 2, 0, 0, 0]
            data = struct.pack(">25I", *header) + bytes(13) + bytes(pixels)
            self.assertEqual(xwd.picture(data), expected)
            with self.assertRaises(ValueError):
                xwd.picture(data[:-1])

    def test_planar_window(self):
        header = [100, 7, 1, 24, 1, 1, 0, 0, 8, 0, 8, 24, 1, 4,
                  0xff0000, 0xff00, 0xff, 8, 256, 0, 1, 1, 0, 0, 0]
        data = struct.pack(">25I", *header) + bytes([1] * 8 + [0] * 16)
        self.assertEqual(xwd.picture(data), png(1, 1, bytes([0, 0, 255, 0])))

    def test_toggle_only_the_reader_we_started(self):
        keys = Mock()
        with patch.object(narrator_session, "running", side_effect=[set(), {42}, {42}, {42}, set()]), \
                patch("time.sleep"):
            session = narrator_session.Session(keys)
            self.assertIsNone(session.poll())
            session.stop()
        self.assertEqual(keys.press.call_args_list, [call("Ctrl+Win+Enter")] * 2)
        with patch.object(narrator_session, "running", return_value={42}):
            with self.assertRaises(RuntimeError):
                narrator_session.Session(keys)
        self.assertEqual(keys.press.call_count, 2)
