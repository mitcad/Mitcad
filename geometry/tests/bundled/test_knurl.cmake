# SPDX-License-Identifier: MIT
# Knurls (mitcad#4614): straight, diagonal and crossed knurls of DIN 82 /
# ISO 13444 on a rod, each one valid solid with the volume of its developed
# profile and no slivers; a band not the face's full length; a small and a
# large diameter; the crossed knurl of pitch 1.0 on a 20 x 30 mm rod timed;
# the refusals in words. Each knurl's phases are printed (MITCAD_TRACE_KNURL,
# mitcad#4861), so that the log shows where its time goes.
target_sources(test_geometry_surfaces PRIVATE tests/test_knurl.cpp)
add_test(NAME geometry.knurl COMMAND test_geometry_surfaces knurl)
set_tests_properties(geometry.knurl PROPERTIES TIMEOUT 600 ENVIRONMENT "MITCAD_TRACE_KNURL=1")
