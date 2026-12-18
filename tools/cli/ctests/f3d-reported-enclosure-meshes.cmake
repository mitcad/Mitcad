# SPDX-License-Identifier: MIT
# A reporter's enclosure and backplate with inserted meshes (GitHub
# mitcad/Mitcad#930, mitcad#2899; f3d-reported-enclosure-meshes-test.py):
# every Base Mesh Feature row brings its mesh in, the backplate's mesh move
# replays, every item is parametric but the face-grouping rows (the
# enclosure's R-Pattern2 since mitcad#4975, its R-Pattern1 since
# mitcad#5012), every item that is not parametric says why, the file's
# final solids come out with their volumes, and the backplate's body from
# its first mesh conversion has the file's face count (mitcad#5072)
# (skipped without the designs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_enclosure_meshes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-enclosure-meshes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-enclosure-meshes")
  set_tests_properties(cli.f3d_reported_enclosure_meshes PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported enclosure meshes: skipped")
endif()
