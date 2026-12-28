# SPDX-License-Identifier: MIT
# The Browser's CAM rows as the design's services name them (mitcad#7223):
# a setup, an operation and a toolpath pattern found by their target, and
# back; plain Qt Core.
target_sources(test_app PRIVATE tests/cam_rows.cpp browser/CamRows.cpp browser/CamRows.hpp)
