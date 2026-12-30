# SPDX-License-Identifier: MIT
# A loudspeaker study's answers (mitcad#7998): its pages' curves, numbers and
# what is missing, a filter's parts as typed, and its pictures: plain Qt Core
# (SimulationResults.cpp comes with simulation_results.cmake,
# SimulationUnits.cpp with simulation_units.cmake, NoteChart.cpp with
# note_chart.cmake, FlowStudy.cpp and NoteTable.cpp with flow_study.cmake,
# ModeShapes.cpp with mode_shapes.cmake).
target_sources(test_app PRIVATE tests/loudspeaker_text.cpp simulate/LoudspeakerText.cpp
               simulate/LoudspeakerText.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
