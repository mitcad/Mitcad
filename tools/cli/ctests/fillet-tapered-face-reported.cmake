# SPDX-License-Identifier: MIT
# Fillets of a tapered aileron's face (mitcad#8064, GitHub #2131), the design
# found by its archive's content id in github-2131/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-tapered-face-reported-test.py): the reported edge from 1.3 to
# 0.01 mm, and a radius tapering along the face; previewed, committed, saved
# and opened again. One test for both: opening the
# design takes most of the time, and it is evaluated once (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  set(name cli.fillet_tapered_face_reported)
  add_test(NAME ${name}
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-tapered-face-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-tapered-face-reported")
  set_tests_properties(${name} PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet tapered face reported: skipped")
  if(WIN32)
    set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
