# SPDX-License-Identifier: MIT
# The pixels a UI test step reads across a line: the header-only
# framework/LinePixels.hpp.
target_sources(test_app PRIVATE tests/line_pixels.cpp framework/LinePixels.hpp)
