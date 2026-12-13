# SPDX-License-Identifier: MIT
# The offset of a ball retainer's spherical pockets after a split by its
# balls (mitcad#4443; f3d-offset-pockets-test.py), the design found by its
# content id in MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP: one offset of the
# eight pockets on one body, parametric, verified and read (the kernel
# offset of the pockets since port patch 4470, mitcad#4470), no other fallback but base
# features; skipped without the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_offset_pockets
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-offset-pockets-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-offset-pockets")
  set_tests_properties(cli.f3d_offset_pockets PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d offset pockets: skipped")
endif()
