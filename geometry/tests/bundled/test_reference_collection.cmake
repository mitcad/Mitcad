# SPDX-License-Identifier: MIT
# Reference Geometry collections (mitcad#3360): a body's edges copied as
# free curves; a whole solid, a face and a curve of three bodies as one
# compound, and collections of faces only and of curves only, written to
# STEP alone and with the design's other bodies: the body's name, a solid,
# a surface model and a curve set in the file, and read back the solid's
# volume, the faces' area and the curves' length. mitcad#3441: a copied
# curve's own name carried by transforms, compounds and a stored shape and
# found where the curve is; a faces-only collection alone in a component a
# product named after it when its definition asks for it. mitcad#3475: the
# curves' own names kept and set again on the B-rep data read back, as a
# detached reference keeps them.
target_sources(test_geometry_base PRIVATE tests/test_reference_collection.cpp)
add_test(NAME geometry.reference_collection
  COMMAND test_geometry_base reference_collection "${CMAKE_CURRENT_BINARY_DIR}/test-files/reference_collection")
set_tests_properties(geometry.reference_collection PROPERTIES TIMEOUT 300)
