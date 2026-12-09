# SPDX-License-Identifier: MIT
# The Hole panel's Placement row under a translator (mitcad#3938): the
# command's own words translated in the context Choice, the values as they
# were; in Finnish with the build's catalogue. Plain Qt Core, header only.
target_sources(test_app PRIVATE tests/hole_choice_labels.cpp commands/HoleChoices.hpp)
