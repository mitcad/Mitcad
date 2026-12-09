# SPDX-License-Identifier: MIT
# Convert to Curve on the case of MitCad Cloud report #1265 (mitcad#3633,
# sketch-convert-curve-reported-test.py): an open path of seven joined
# lines rebuilt with commands (tests/convert_curve_reported_rebuilt.json),
# saved in the work folder as seven-line-path-rebuilt.mitcad with its
# SHA-256 printed, and, when `cloud-1265/` under MITCAD_MITCAD_REPORTED is
# there, the reporter's design from the report's archive (archive and
# design found by their content ids, the design written into the work
# folder) and each loose design in that folder: the path, found from the
# sketch alone, becomes one editable spline on its two end points within
# the default tolerance, nothing else in the sketch changes, the spline is
# kept by a save and an open, Undo gives the lines back and Redo the
# spline. Runs without the folder (the rebuilt case only).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_convert_curve_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-convert-curve-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --scripts "${CMAKE_CURRENT_SOURCE_DIR}/tests"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-convert-curve-reported")
  set_tests_properties(cli.sketch_convert_curve_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.sketch_convert_curve_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
