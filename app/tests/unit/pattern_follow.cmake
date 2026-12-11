# SPDX-License-Identifier: MIT
# What Pattern's Pattern to Follow takes (mitcad#4206): the patterns, and not
# a feature the model refuses, without the refusal leaving the check: plain
# Qt Core and the command context's interface.
target_sources(test_app PRIVATE tests/pattern_follow.cpp commands/PatternFollow.cpp commands/PatternFollow.hpp
               framework/Command.cpp framework/Command.hpp)
