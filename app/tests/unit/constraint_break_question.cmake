# SPDX-License-Identifier: MIT
# The question before a move off assembly constraints (mitcad#5818): its
# texts, the types by the Type list's names in English and in Finnish
# (mitcad#6202, the build's catalogue), and its message box on the
# offscreen platform.
target_sources(test_app PRIVATE tests/constraint_break_question.cpp motion/ConstraintBreakQuestion.cpp
               motion/ConstraintBreakQuestion.hpp commands/ConstraintTypeChoice.hpp
               framework/Language.cpp framework/Language.hpp)
