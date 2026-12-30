# SPDX-License-Identifier: MIT
# The reported link (MitCad Cloud report #1381, mitcad#3776) rebuilt: three
# hollow bosses joined by a web with two pockets whose 3 mm walls end in cusps
# where the web's outer edges run tangentially into the bosses' feet. Rounded
# with 1.5: the rims, each rim alone (mitcad#7758), the lower side's two one after
# the other (mitcad#7813), the floors, rims and floors
# together and the rims with the web's outer edges (which take 151.12 mm3,
# mitcad#7309) build as one valid closed solid; the web's right top strip
# picked as a face is a known failure, refused in a Fillet's words, placed (no
# bevels, a convex and a concave rounding meeting in a cusp never said as a
# narrow face). The corner words of the narrow face's refusal follow the
# command (roundings in Fillet, bevels in Chamfer).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_web_pocket_cusps.cpp)
add_test(NAME geometry.fillet_web_pocket_cusps COMMAND test_geometry_fillet_t_z fillet_web_pocket_cusps)
# (The trace says which step of which rounding takes the time, mitcad#7245: the
# kernel's removal of a strip that cannot be closed took up to 661 s.)
set_tests_properties(geometry.fillet_web_pocket_cusps PROPERTIES TIMEOUT 900
  ENVIRONMENT "MITCAD_DRESSUP_TRIES=1")
if(APPLE)
  # This is a geometry correctness check. The optimized arm64 build can
  # take over 900 CPU seconds, and the full suite can spend 1,200 seconds
  # of wall time while still using the CPU for most of the test.
  set_tests_properties(geometry.fillet_web_pocket_cusps PROPERTIES TIMEOUT 1800)
endif()
