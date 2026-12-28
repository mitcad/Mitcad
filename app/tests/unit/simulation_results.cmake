# SPDX-License-Identifier: MIT
# The Simulate workspace's results (mitcad#1335): the simulation_field answer read,
# the color scale and the log line: plain Qt Core.
target_sources(test_app PRIVATE tests/simulation_results.cpp simulate/SimulationResults.cpp
               simulate/SimulationResults.hpp simulate/InfillResults.cpp simulate/InfillResults.hpp
               simulate/FlowScene.cpp simulate/FlowScene.hpp simulate/ExperimentalNotice.cpp
               simulate/ExperimentalNotice.hpp simulate/ResultsRangeNote.cpp simulate/ResultsRangeNote.hpp)
