# SPDX-License-Identifier: MIT
# Select Parent and Select Child (mitcad#5212): each kind's parent, a body
# of a component placed twice in the occurrence it was picked in, the top of
# the tree, merged selections, the stack back down and the Ctrl+Shift+wheel's
# keys and notches. framework/SelectionStep.hpp is header-only;
# framework/Selection.cpp is in test_app already.
target_sources(test_app PRIVATE tests/selection_step.cpp framework/SelectionStep.hpp)
