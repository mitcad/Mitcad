# SPDX-License-Identifier: MIT
# The types of faces' surfaces (mitcad#5960): Measure's face and edge titles
# on OCCT's shapes (primitives, a B-spline conversion, free-form faces and
# curves), and Surface Type Analysis' definition, query, result area's
# words, log line and overlay with its legend (the theme's colors from
# Theme.cpp, already in test_app).
target_sources(test_app PRIVATE tests/surface_type_analysis.cpp commands/SurfaceTypeAnalysis.cpp
               commands/SurfaceTypeAnalysis.hpp commands/PrintAnalysis.cpp commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
target_link_libraries(test_app PRIVATE TKPrim TKTopAlgo TKG3d TKGeomBase TKBRep TKMath)
