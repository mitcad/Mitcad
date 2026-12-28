# SPDX-License-Identifier: MIT
# Shell of the reporter's wing section of mitcad#7296 (GitHub #2021: the
# shell ran into the kernel's time limit), the design in github-2021/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-two-rail-wing-reported-test.py), one test a wall, so that they run
# beside each other: 2, 1 and 0.8 mm inside, Sharp, the loft's blunt end
# removed, previewed and committed; one valid solid, the outside unchanged;
# the 2 mm one saved and opened again, the others undone (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  # <test's end>:<wall>:<more arguments>
  foreach(part ":2:--reopen" "_wall_1:1:" "_wall_0_8:0.8:")
    string(REGEX MATCH "^([^:]*):([^:]*):(.*)$" matched "${part}")
    set(name cli.shell_two_rail_wing_reported${CMAKE_MATCH_1})
    set(wall ${CMAKE_MATCH_2})
    set(more ${CMAKE_MATCH_3})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-two-rail-wing-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/shell-two-rail-wing-reported-${wall}"
              --wall ${wall} ${more})
    set_tests_properties(${name} PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "shell two-rail wing reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
