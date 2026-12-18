# SPDX-License-Identifier: MIT
# A sketch dimension of a part saved with a feature stream, edited after its
# import (mitcad#5443): the reporter's sheet metal bracket of GitHub #1529,
# in github-1529/ under MITCAD_MITCAD_REPORTED
# (sldprt-feature-dimension-reported-test.py). Its base flange's sketch
# carries the file's two distances between lines and its tab's length, read
# from the newer layout of the dimension nodes; the tab made longer, the
# sketch solves, no feature fails and the bodies grow (skipped without the
# part).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sldprt_feature_dimension_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-feature-dimension-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sldprt-feature-dimension-reported")
  set_tests_properties(cli.sldprt_feature_dimension_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sldprt feature dimension reported: skipped")
endif()
