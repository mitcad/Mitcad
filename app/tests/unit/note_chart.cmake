# SPDX-License-Identifier: MIT
# A line chart in a panel's note row (mitcad#3354): its round ticks, their
# texts, the axes from zero and the points' places, and the load–
# displacement curve and the tensile strength's lines of the Simulate workspace:
# plain Qt Core.
target_sources(test_app PRIVATE tests/note_chart.cpp framework/NoteChart.cpp framework/NoteChart.hpp
               simulate/NonlinearSteps.cpp simulate/NonlinearSteps.hpp)
