# SPDX-License-Identifier: MIT
# A second Wrap Body of a ring an earlier wrap made (mitcad#5803, MitCad
# Cloud report 2249), the design found by its content id in cloud-2249/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (wrap-body-again-reported-test.py): Body8, a joined circular pattern of
# a wrapped tile, bent again round the z axis from one of its flat faces;
# one valid solid with its faces' names, of the volume the bend's stretch
# gives, the earlier features as they were, the same after a recompute and
# reopening; the bend's "space map:" lines printed (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wrap_body_again_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wrap-body-again-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wrap-body-again-reported")
  set_tests_properties(cli.wrap_body_again_reported PROPERTIES TIMEOUT 1500
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "wrap body again reported: skipped")
  if(WIN32)
    set_property(TEST cli.wrap_body_again_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
