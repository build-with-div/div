"""A static Skia build has no separate archive for its Vulkan parts."""
import unittest

from tools.licensing import vulkan_notices
from tools.licensing.common import ROOT, load_ledger
from tools.release.demo_notices import Component


class VulkanNotices(unittest.TestCase):
    def test_cli_and_demos_carry_the_same_native_texts(self):
        skia = Component("Skia")
        vulkan_notices.for_demos([skia], set(), ROOT)
        self.assertFalse(skia.texts)
        vulkan_notices.for_demos([skia], {("ash", "0.38.0+1.3.281")}, ROOT)
        self.assertEqual(len(skia.texts), 1)
        body = skia.texts[0][1]
        self.assertEqual(body, vulkan_notices.generated(load_ledger(), ROOT)[vulkan_notices.COPY])
        for text in ("Advanced Micro Devices", "Permission is hereby granted", "Khronos",
                     "Google Inc.", "LunarG", "Valve Corporation", "Apache License"):
            self.assertIn(text, body)

    def test_ash_licence_is_the_one_in_the_ledger(self):
        ash = next(m for m in load_ledger().materials if m.name == "ash")
        self.assertIn("Copyright (c) 2016 ASH", (ROOT / ash.notice).read_text(encoding="utf-8"))
        self.assertIn(ash.version, (ROOT / "Cargo.lock").read_text(encoding="utf-8"))
