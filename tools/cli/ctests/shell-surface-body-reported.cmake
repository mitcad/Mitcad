# SPDX-License-Identifier: MIT
# Shell of the reporter's body stitched from surfaces (mitcad#6761, GitHub
# #1939: the shell was built with a broken inside and no warning), the design
# in github-1939/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-surface-body-reported-test.py): 1, 2 and 3 mm inside, Sharp, as
# reported, and 2 mm Rounded, each a wall without faces crossing each other
# or a refusal in words that paints faces (skipped without the design). One
# test a thickness: the reporter's kernel took some 10 s for each shell, and
# the cavity comes after it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case "1:sharp" "2:sharp" "3:sharp" "2:rounded")
    string(REPLACE ":" ";" case "${case}")
    list(GET case 0 wall)
    list(GET case 1 type)
    set(rounded "")
    if(type STREQUAL "rounded")
      set(rounded "--rounded")
    endif()
    set(name cli.shell_surface_body_reported_${type}_${wall})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-surface-body-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/shell-surface-body-reported-${type}-${wall}"
              --wall ${wall} ${rounded})
    set_tests_properties(${name} PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "shell surface body reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
