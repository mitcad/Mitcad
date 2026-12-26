# SPDX-License-Identifier: MIT
# A sketch dimension of a part saved with a feature stream, edited after its
# import (mitcad#5443): the reporter's sheet metal bracket of GitHub #1529,
# in github-1529/ under MITCAD_MITCAD_REPORTED
# (sldprt-feature-dimension-reported-test.py). Its "feature history:" line:
# every feature translated and the history replayed to the stored bodies
# (mitcad#4797, mitcad#5234). Its base flange's sketch carries the file's two
# distances between lines and its tab's length, read from the newer layout of
# the dimension nodes; the tab made longer, the sketch solves, no feature
# fails and the bodies grow (skipped without the part).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sldprt_feature_dimension_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-feature-dimension-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sldprt-feature-dimension-reported")
  # The import's traces (standard error, printed on a failure): after each
  # item, the stored body's material the replay lacks, so that a replay that
  # differs at its end names where it first deviates (the part keeps no
  # history state after each feature).
  set_tests_properties(cli.sldprt_feature_dimension_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_IMPORT_TRACE=1;MITCAD_IMPORT_TRACE_LACK=1"
    SKIP_REGULAR_EXPRESSION "sldprt feature dimension reported: skipped")
endif()
