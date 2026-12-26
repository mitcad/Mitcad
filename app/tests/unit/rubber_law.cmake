# SPDX-License-Identifier: MIT
# A material's rubber as the Materials window edits it and the force over the
# movement in the Results panel (mitcad#6862): what is missing, what goes to
# the model, the fit in words and the charts: plain Qt Core
# (SimulationUnits.cpp comes with simulation_units.cmake, NoteChart.cpp and
# NonlinearSteps.cpp with note_chart.cmake, NoteTable.cpp with
# flow_study.cmake).
target_sources(test_app PRIVATE tests/rubber_law.cpp print/RubberLaw.cpp print/RubberLaw.hpp)
