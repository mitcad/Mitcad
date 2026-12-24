# SPDX-License-Identifier: MIT
# Dense DXF drawings and a design with a long outline, each stage timed
# (mitcad#4966; dense-dxf-timing-test.py): a generated drawing of 22571
# polyline vertices inserted (Insert DXF, the sketch and profiles queries),
# exactly its lines and arcs and 203 profiles; a generated design of a
# 777-segment outline with two pockets: each pocket's depth edited, two new
# sketches, a line and the top face's outline projected; with the reported
# files under MITCAD_MITCAD_REPORTED the same on them. Every stage's time
# is printed; each has a limit, the most a person waits for it. Timed
# alone. A stage's time is the smaller of its wall and processor time,
# and a run with a stage over its limit runs again, at most three tries
# (mitcad#5512), so that the load of a full parallel test run beside it
# does not fail it; each stage prints the features it evaluated. With
# GitHub #1836's drawing under MITCAD_MITCAD_REPORTED (github-1836/,
# mitcad#5889): its insert in inches with exactly its curves, points,
# profiles and outline set, and a plate under it, each stage printed
# without a limit (a few seconds). The outline set raised on the plate by
# Extrude Join is cli.dense_dxf_raise_timing_reported
# (dense-dxf-raise-timing.cmake, twice a day); the Emboss raise and the
# raises' edits run by hand (--raises-1836-all). The test's own limit is
# the 100 s a ctest may take.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.dense_dxf_timing
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/dense-dxf-timing-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/dense-dxf-timing")
  set_tests_properties(cli.dense_dxf_timing PROPERTIES TIMEOUT 100 RUN_SERIAL TRUE
    LABELS timing ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.dense_dxf_timing APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
