# SPDX-License-Identifier: MIT
# The sketch's projection commands and the project symbol told apart by
# their drawings and their muted outlines, and the other icon collisions the
# review corrected (mitcad#3342) and the ones it noted for a later look
# (mitcad#3440), and the Envelope's dashed hull read as a closed outline at
# 16 px (mitcad#5939).
target_sources(test_app PRIVATE tests/distinct_icons.cpp)
