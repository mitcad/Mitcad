# SPDX-License-Identifier: MIT
# New-design sketch display (mitcad#3618): the readouts' number styles,
# fixed or without trailing zeros, for lengths and angles, and the styles
# a design's units answer gives (a header); plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_number_style.cpp sketch/SketchLengthText.hpp)
