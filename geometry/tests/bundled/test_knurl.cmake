# SPDX-License-Identifier: MIT
# Knurls (mitcad#4614): straight, diagonal and crossed knurls of DIN 82 / ISO
# 13444 on a rod, each one valid solid with the volume of its developed
# profile and no slivers; a band not the face's full length; a rod on a
# collar; the refusals in words.
# Refused too: material not whole under the band (mitcad#7290).
target_sources(test_geometry_surfaces PRIVATE tests/test_knurl.cpp)
add_test(NAME geometry.knurl COMMAND test_geometry_surfaces knurl)
set_tests_properties(geometry.knurl PROPERTIES TIMEOUT 600)
