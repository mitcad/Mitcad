# SPDX-License-Identifier: MIT
# Rebuild Surface through OCCT on the reported design (mitcad#6976,
# rebuild-surface-test.py): a G2 blend of about 80 x 6 control points within
# 0.02 mm with far fewer, by the preview's report and by the STEP file, and
# still G2 to both sheets; a net too coarse refused in words.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.rebuild_surface
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/rebuild-surface-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --design "${CMAKE_SOURCE_DIR}/tools/ui-scripts/rebuild-surface.json"
            --work "${CMAKE_CURRENT_BINARY_DIR}/rebuild-surface")
  set_tests_properties(cli.rebuild_surface PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.rebuild_surface APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
