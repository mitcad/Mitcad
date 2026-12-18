# SPDX-License-Identifier: MIT
# Movement levels of components (mitcad#5279): the window's level, its
# ceiling and the cycle among the allowed levels: plain Qt Core.
target_sources(test_app PRIVATE tests/movement_levels.cpp motion/MovementLevels.cpp motion/MovementLevels.hpp)
