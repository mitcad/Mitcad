# SPDX-License-Identifier: MIT
# The undo steps of an action taken back without a trace on Redo, or joined
# into one (mitcad#6469): plain Qt Core.
target_sources(test_app PRIVATE tests/undo_steps.cpp framework/UndoSteps.cpp framework/UndoSteps.hpp)
