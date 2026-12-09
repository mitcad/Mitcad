# SPDX-License-Identifier: MIT
# A Circular Pattern of an emboss and its rounding whose faces come in
# pieces, built once (mitcad#3751; circular-pattern-split-faces-test.py):
# with Adjust and with Identical, the pattern's trace says "copies built
# once and combined" (no refusal by the result check accepted, mitcad#3815:
# the rounding tangent to the body's face is copied as the features made
# it and glued on), and the body has the faces by name, their areas, the
# volume and the area that the copy-by-copy build
# (MITCAD_NO_PATTERN_COPY_ONCE) gives, the copies' split faces among them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.circular_pattern_split_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/circular-pattern-split-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/circular-pattern-split-faces")
  set_tests_properties(cli.circular_pattern_split_faces PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.circular_pattern_split_faces APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
