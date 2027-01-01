# SPDX-License-Identifier: MIT
# Geometry analysis: physical properties, measurement, interference,
# sections and shape comparison with OCCT (no Qt).
add_library(mitcad_geometry_analysis STATIC
  src/body_faces.hpp
  src/common.cpp
  src/compare.cpp
  src/convert.hpp
  src/face_integral.cpp
  src/face_integral.hpp
  src/failed_pairs.cpp
  src/failed_pairs.hpp
  src/interference.cpp
  src/kept_integrals.cpp
  src/kept_integrals.hpp
  src/left_beyond.cpp
  src/left_beyond.hpp
  src/measure.cpp
  src/mesh_section.cpp
  src/mesh_section.hpp
  src/properties.cpp
  src/section.cpp
  src/shared_room.cpp
  src/shared_room.hpp
  src/solid_lines.cpp
  src/trimmed_box.cpp
  include/mitcad/analysis/common.hpp
  include/mitcad/analysis/compare.hpp
  include/mitcad/analysis/interference.hpp
  include/mitcad/analysis/measure.hpp
  include/mitcad/analysis/properties.hpp
  include/mitcad/analysis/section.hpp
  include/mitcad/analysis/solid_lines.hpp
  include/mitcad/analysis/trimmed_box.hpp)
target_include_directories(mitcad_geometry_analysis PUBLIC include)
# TKG3d is public for GProp_GProps (common.hpp's integrals).
target_link_libraries(mitcad_geometry_analysis
  PUBLIC TKernel TKMath TKBRep TKG3d
  PRIVATE TKG2d TKGeomBase TKGeomAlgo TKTopAlgo TKPrim TKBO mitcad_warnings)

if(BUILD_TESTING)
  # A test of the geometry's base bundle (geometry/CMakeLists.txt, mitcad#2497).
  target_sources(test_geometry_base PRIVATE tests/test_analysis.cpp)
  target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_analysis TKG3d TKGeomBase TKGeomAlgo TKTopAlgo
                                                   TKPrim TKBO TKFillet)
  add_test(NAME geometry.analysis COMMAND test_geometry_base geometry_analysis)
  # When a point counts as inside a body (mitcad#6097).
  target_sources(test_geometry_base PRIVATE tests/test_points_inside.cpp)
  add_test(NAME geometry.points_inside COMMAND test_geometry_base points_inside)
endif()

if(BUILD_TESTING)
  # Where the boolean differences of two nearly coincident bodies spend
  # their time, stage by stage and face pair by face pair, on bodies written
  # as the kernel's B-rep data (mitcad#5280): run by hand on the
  # final bodies an import writes with MITCAD_IMPORT_DUMP
  # (tools/cli/f3d-compare-booleans-probe-test.py).
  add_executable(test_probe_compare_booleans tests/probe_compare_booleans.cpp)
  target_link_libraries(test_probe_compare_booleans PRIVATE TKernel TKMath TKBRep TKG3d TKGeomBase TKGeomAlgo
                                                            TKTopAlgo TKBO mitcad_warnings)
endif()
