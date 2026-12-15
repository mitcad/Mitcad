# SPDX-License-Identifier: MIT
# Export Turntable's content animation (mitcad#3840): the frames' times over
# an exploded view's or a motion study's span, the frame counts a span
# suggests, the fit of a box and Follow the parts' framing (mitcad#4581: fits
# at several places, interpolated between neighbours, widened where a frame's
# parts need more). view/Turntable.cpp (its frame
# limit) is already in test_app by tests/unit/turntable.cmake.
target_sources(test_app PRIVATE tests/turntable_animation.cpp view/TurntableAnimation.cpp view/TurntableAnimation.hpp)
