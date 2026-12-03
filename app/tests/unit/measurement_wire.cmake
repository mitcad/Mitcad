# SPDX-License-Identifier: MIT
# Measure's dimension line, end marks and guides (mitcad#2989): OCCT's edges
# and vertices, the usable parts kept, the log's lines; no view.
target_sources(test_app PRIVATE tests/measurement_wire.cpp view/MeasurementWire.cpp view/MeasurementWire.hpp)
target_link_libraries(test_app PRIVATE TKTopAlgo TKBRep)
