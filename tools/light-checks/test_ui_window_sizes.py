#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-window-sizes.py on fixture scripts and a fixture driver (mitcad#5410)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

DRIVER = """// SPDX-License-Identifier: MIT
  } else if (name == QLatin1String("native-resize") || name == QLatin1String("window-resize")) {
    if (!toNumber(a.at(0), width) || !toNumber(a.at(1), height) || width < 820 || height < 520 ||
        width > 10000 || height > 10000) {
"""

SCRIPT = """# SPDX-License-Identifier: MIT
window-resize 1280 860
window-resize 820 520
  window-resize 640 440
native-resize 1400 500
window-resize ${W} ${H}
dialog-resize 100 100
window-resize 12000 900
"""


class UiWindowSizes(lctest.Case):
    def test_sizes_out_of_the_drivers_range(self):
        self.write({"app/framework/TestDriverDocumentWindows.cpp": DRIVER, "tools/ui-scripts/a.mitcad-ui": SCRIPT})
        status, lines = self.check("ui-window-sizes.py", "--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(": ")[0] for line in self.findings(lines)], [
            "tools/ui-scripts/a.mitcad-ui:4", "tools/ui-scripts/a.mitcad-ui:5", "tools/ui-scripts/a.mitcad-ui:8"])
        self.assertIn("takes widths 820 to 10000 and heights 520 to 10000", self.findings(lines)[0])

    def test_the_limits_come_from_the_driver(self):
        self.write({"app/framework/TestDriverDocumentWindows.cpp": DRIVER.replace("820", "600").replace("520", "400"),
                    "tools/ui-scripts/a.mitcad-ui": "window-resize 640 440\n"})
        status, lines = self.check("ui-window-sizes.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_a_changed_script_is_read_whole(self):
        self.base({"app/framework/TestDriverDocumentWindows.cpp": DRIVER,
                   "tools/ui-scripts/a.mitcad-ui": "window-resize 640 440\n",
                   "tools/ui-scripts/b.mitcad-ui": "window-resize 640 440\n"})
        status, lines = self.check("ui-window-sizes.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.commit({"tools/ui-scripts/b.mitcad-ui": "window-resize 640 440\nwait 10\n"})
        status, lines = self.check("ui-window-sizes.py", "--base", "base")
        self.assertEqual([line.split(": ")[0] for line in self.findings(lines)], ["tools/ui-scripts/b.mitcad-ui:1"])


if __name__ == "__main__":
    lctest.main()
