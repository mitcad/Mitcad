# SPDX-License-Identifier: MIT
# Data exchange: STEP, IGES, STL and OBJ with OCCT (no Qt).
add_library(mitcad_geometry_io STATIC
  src/exchange.cpp
  src/iges.cpp
  src/mesh.cpp
  src/obj.cpp
  src/step.cpp
  src/stl.cpp
  src/xcaf.cpp
  src/xcaf.hpp
  include/mitcad/io/body.hpp
  include/mitcad/io/exchange.hpp
  include/mitcad/io/iges.hpp
  include/mitcad/io/mesh.hpp
  include/mitcad/io/obj.hpp
  include/mitcad/io/step.hpp
  include/mitcad/io/stl.hpp)
# Shaded meshes of faces (USDZ export, mitcad#123).
target_sources(mitcad_geometry_io PRIVATE
  src/face_mesh.cpp
  include/mitcad/io/face_mesh.hpp)
# Two display meshings compared face by face (mitcad-cli mesh-compare, mitcad#644).
target_sources(mitcad_geometry_io PRIVATE
  src/mesh_compare.cpp
  src/mesh_hold.cpp
  include/mitcad/io/mesh_compare.hpp)
# Display triangulations kept in the result store (mitcad#858).
target_sources(mitcad_geometry_io PRIVATE
  src/mesh_store.cpp
  include/mitcad/io/mesh_store.hpp)
# STEP names in raw bytes of another code page than UTF-8 (mitcad#1002).
target_sources(mitcad_geometry_io PRIVATE
  src/step_names.cpp
  src/step_names.hpp)
target_include_directories(mitcad_geometry_io PUBLIC include)
target_link_libraries(mitcad_geometry_io
  PUBLIC TKernel TKMath TKG3d TKBRep TKMesh
  PRIVATE TKTopAlgo TKGeomBase TKShHealing TKXSBase TKDE TKDESTEP TKDEIGES TKDESTL TKDEOBJ TKRWMesh
          TKLCAF TKCAF TKXCAF mitcad_warnings)
# The faces' true areas of the mesh comparison come from the analysis
# library's integrals, as every area MitCad reports (mitcad#1200).
target_link_libraries(mitcad_geometry_io PRIVATE mitcad_geometry_analysis)
# The STEP read runs as one of the geometry's operations, so that a crash
# inside OCCT's reader is an error (guard.hpp, mitcad#2028). mitcad_geometry
# does not link this library: no cycle.
target_link_libraries(mitcad_geometry_io PRIVATE mitcad_geometry)

if(BUILD_TESTING)
  # A test of the geometry's base bundle (geometry/CMakeLists.txt, mitcad#2497).
  target_sources(test_geometry_base PRIVATE tests/test_io.cpp)
  target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io TKTopAlgo TKPrim TKBO TKFillet)
  # The test writes STEP assemblies through OCCT's documents (mitcad#1274).
  target_link_libraries(test_geometry_base PRIVATE TKXSBase TKDE TKDESTEP TKLCAF TKCAF TKXCAF)
  # One ctest per group of the test's cases (mitcad#2845: the whole test
  # needed about 4 GB at its peak; kIoCases in tests/test_io.cpp names the
  # groups), each writing its files into a folder of its own; the
  # building-scale round faces are four (mitcad#2892: 3.7 GB as one;
  # mitcad#2920: the cone's counts apart from the floors and the tank's).
  foreach(group step iges read_stopped stl obj placements face_colors mesh mesh_reuse mesh_compare mesh_stopped
                building_scale_sphere building_scale_round_faces building_scale_small_faces
                building_scale_meshed_in_place building_scale_cone_faces)
    add_test(NAME geometry.io.${group}
      COMMAND test_geometry_base geometry_io "${CMAKE_CURRENT_BINARY_DIR}/test-files/${group}" ${group})
  endforeach()
  # The view's meshing of an exported body face by face (mitcad#3031), and
  # the exports' meshing at a preset with the faces it leaves without
  # triangles (mitcad#2954, --export): a probe, no test of its own.
  add_executable(test_probe_face_meshing tests/probe_face_meshing.cpp)
  target_link_libraries(test_probe_face_meshing
    PRIVATE mitcad_geometry_io TKTopAlgo TKBRep TKGeomBase TKShHealing mitcad_warnings)
endif()

# The 3D annotations of STEP AP242 files (mitcad#7236).
target_sources(mitcad_geometry_io PRIVATE
  src/step_annotations.hpp
  src/step_annotations_read.cpp
  src/step_annotations_write.cpp
  include/mitcad/io/step_annotation.hpp)
if(BUILD_TESTING)
  target_sources(test_geometry_base PRIVATE tests/test_step_annotations.cpp)
  foreach(group kinds tree files)
    add_test(NAME geometry.io.annotations_${group}
      COMMAND test_geometry_base step_annotations "${CMAKE_CURRENT_BINARY_DIR}/test-files/annotations_${group}" ${group})
  endforeach()
  # The public files of other programs under MITCAD_IPT_CORPUS; skipped
  # without them.
  set_tests_properties(geometry.io.annotations_files PROPERTIES SKIP_RETURN_CODE 77)
endif()

# The view's meshes at an apex of a surface: a node for each triangle there
# and the surface's normal beside it (mitcad#5624).
target_sources(mitcad_geometry_io PRIVATE
  src/apex_mesh.cpp
  include/mitcad/io/apex_mesh.hpp)
