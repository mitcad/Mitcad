# SPDX-License-Identifier: MIT
# The end face of a thin wedge rounded at a constant 0.95 mm, where the
# roundings of its two sides meet (W-379, GitHub #2131): the reported design,
# found by its archive's content id in github-2131/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-face-constant-reported-test.py); previewed, committed, saved, opened
# again and measured (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  set(name cli.fillet_face_constant_reported)
  add_test(NAME ${name}
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-face-constant-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-face-constant-reported")
  set_tests_properties(${name} PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet face constant reported: skipped")
  if(WIN32)
    set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
