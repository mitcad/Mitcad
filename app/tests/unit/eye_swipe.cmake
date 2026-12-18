# SPDX-License-Identifier: MIT
# The Browser's eye swipe (mitcad#5167): what it does with each row it
# passes, its undo step's name, its log lines and its scrolling; its calls
# in order while the model is busy (mitcad#5186).
target_sources(test_app PRIVATE tests/eye_swipe.cpp browser/EyeSwipe.cpp browser/EyeSwipe.hpp)
