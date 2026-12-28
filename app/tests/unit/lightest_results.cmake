# SPDX-License-Identifier: MIT
# The target Lightest in words (mitcad#6645): the numbers beside the wanted
# ones, the rounds, what is said of a result that holds, does not hold or can
# buckle, how much less plastic a print takes, the progress and the log line:
# plain Qt Core. simulate/InfillResults.cpp, which simulation_results.cmake
# brings, reads it too.
target_sources(test_app PRIVATE tests/lightest_results.cpp simulate/LightestResults.cpp
               simulate/LightestResults.hpp)
