# SPDX-License-Identifier: MIT
# An optimized infill in words (mitcad#6068): the zones, the wall loops
# tried and the comparison with uniform infill of the same mass, a lower
# safety factor said, and the log line: plain Qt Core
# (simulate/InfillResults.cpp comes with simulation_results.cmake).
target_sources(test_app PRIVATE tests/infill_results.cpp)
