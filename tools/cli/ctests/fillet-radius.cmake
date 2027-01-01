# SPDX-License-Identifier: MIT
# Fillet Radius (mitcad#8202, GitHub #2190) with the real kernel.
# tests/fillet_radius.json: a modelled block's rounding of radius 6 set to 3
# and 9, read back with Measure's query, over changes before it, Undo and Redo,
# a lost reference and a radius with no room; the reported case, a hole beside
# the rounding; roundings that roll along it or meet it in a corner; and walls
# in pieces, a bore's (Radial Dimension's) and a rounding's (W-1000).
# fillet-radius-imported-test.py: the same rounding on a solid read from a
# STEP file, saved and reopened.
add_test(NAME cli.fillet_radius
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_radius.json")
set_tests_properties(cli.fillet_radius PROPERTIES TIMEOUT 100)
if(WIN32)
  set_property(TEST cli.fillet_radius APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
mitcad_script_round_trip(fillet_radius)

find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_radius_imported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-radius-imported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-radius-imported")
  set_tests_properties(cli.fillet_radius_imported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
