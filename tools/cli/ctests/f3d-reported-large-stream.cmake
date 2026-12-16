# SPDX-License-Identifier: MIT
# The reported .f3z package of MitCad Cloud report #1972 (mitcad#5136;
# f3d-reported-large-stream-test.py), found by its zip's content id in
# cloud-1972/ under MITCAD_MITCAD_REPORTED: its design segment's BulkStream
# declares more than 256 MiB, and the import's item count (the design's
# streams and the documents it refers to, read as the import reads them)
# and, with the application built, its import worker's listing of the
# documents referred to succeed with no zip-limit error; no replay
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  set(mitcad_large_stream_app)
  if(TARGET mitcad)
    set(mitcad_large_stream_app --app "$<TARGET_FILE:mitcad>")
  endif()
  add_test(NAME cli.f3d_reported_large_stream
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-large-stream-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-large-stream"
            ${mitcad_large_stream_app})
  set_tests_properties(cli.f3d_reported_large_stream PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported large stream: skipped")
  if(WIN32)
    set_property(TEST cli.f3d_reported_large_stream APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
