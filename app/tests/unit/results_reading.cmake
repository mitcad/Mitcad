# SPDX-License-Identifier: MIT
# What the pointer reads on a study's results (mitcad#8205): plain Qt Core
# (SimulationResults.cpp comes with simulation_results.cmake,
# SimulationUnits.cpp with simulation_units.cmake).
target_sources(test_app PRIVATE tests/results_reading.cpp simulate/ResultsReading.cpp simulate/ResultsReading.hpp)
