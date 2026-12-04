# SPDX-License-Identifier: MIT
# Check Geometry (mitcad#3113): the query's bodies from the picks, the
# query, the findings in words, the result's rows with their places and
# links, the result area's text and the log line: plain Qt Core
# (framework/LengthUnits.cpp is in test_app already).
target_sources(test_app PRIVATE tests/check_geometry.cpp commands/CheckGeometry.cpp commands/CheckGeometry.hpp)
