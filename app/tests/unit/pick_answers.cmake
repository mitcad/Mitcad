# SPDX-License-Identifier: MIT
# Each displayed object asked once per pick (mitcad#6227,
# view/PickAnswers.hpp): plain C++.
target_sources(test_app PRIVATE tests/pick_answers.cpp view/PickAnswers.hpp)
