# SPDX-License-Identifier: MIT
# Faces narrower than a tolerance taken out of a stored body (mitcad#4822):
# a ring of bands 0.004 mm wide between two blocks and a band round two
# cylinders taken out at 0.01 mm, the faces around them sewn into one valid
# closed solid with their names, the body cleaned not changed; bands 0.03 mm
# wide kept and listed; a plain block left alone.
target_sources(test_geometry_base PRIVATE tests/test_sliver_faces.cpp)
add_test(NAME geometry.sliver_faces COMMAND test_geometry_base sliver_faces)
