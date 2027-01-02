import unittest

from tools.qualification import mac_chrome


class LaunchCommand(unittest.TestCase):
    def test_other_systems_keep_the_command(self):
        command = ["chrome", "--headless", "about:blank"]
        self.assertIs(mac_chrome.launch_command(command, "linux"), command)

    def test_a_mac_gets_scrollbars_that_take_room(self):
        command = mac_chrome.launch_command(["chrome", "--headless", "about:blank"], "macos")
        self.assertEqual(command[0], "chrome")
        self.assertIn("--headless", command)
        self.assertEqual(command[-2:], ["-AppleShowScrollBars", "Always"])
        self.assertNotIn("about:blank", command)

    def test_the_blank_page_is_last(self):
        with self.assertRaises(ValueError):
            mac_chrome.launch_command(["chrome", "about:blank", "--headless"], "macos")


if __name__ == "__main__":
    unittest.main()
