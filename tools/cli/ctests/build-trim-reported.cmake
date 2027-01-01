# SPDX-License-Identifier: MIT
# Members of the frame of MitCad Cloud report #2838 trimmed to one face
# (mitcad#8196), the design found in cloud-2838/ under MITCAD_MITCAD_REPORTED,
# with the real kernel (build-trim-reported-test.py): five of them, a brace
# among them and on both sides of the face, flush, with a gap, after the face
# moves, undone, and saved and opened again (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_trim_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-trim-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-trim-reported")
  set_tests_properties(cli.build_trim_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "build trim reported: skipped")
  if(WIN32)
    set_property(TEST cli.build_trim_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
