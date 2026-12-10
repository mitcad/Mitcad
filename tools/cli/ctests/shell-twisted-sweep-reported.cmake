# SPDX-License-Identifier: MIT
# Shell on the reported design of GitHub mitcad/Mitcad#1187 (mitcad#3527)
# under MITCAD_MITCAD_REPORTED in github-1187/: a twisted, flaring hexagonal
# cup (Sweep1 turned 120 degrees and scaled to 2, Fillet1 4 mm on its six
# side edges, Fillet2 2 mm on its bottom rim) shelled 2 mm inside, Sharp, its
# top open: the preview and the feature build one body, the top open and the
# inside of the wall along the sides, with a warning that the rim's rounding
# closes up at this wall thickness (mitcad#3984); then 1 mm, thinner than the
# rim's rounding, which builds without a warning (mitcad#3984)
# (shell-twisted-sweep-reported-test.cmake; skipped without the archive; the
# synthetic case is geometry.shell_twisted_sweep).
add_test(NAME cli.shell_twisted_sweep_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shell-twisted-sweep-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/shell-twisted-sweep-reported-test.cmake")
set_tests_properties(cli.shell_twisted_sweep_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "shell twisted sweep reported: skipped" TIMEOUT 900)
if(WIN32)
  set_property(TEST cli.shell_twisted_sweep_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
