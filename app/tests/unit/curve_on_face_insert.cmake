# SPDX-License-Identifier: MIT
# Curve on Face's insert of a point clicked on the curve between two, on a
# face of the curve's own component and of another one taken into the
# design (mitcad#4145, mitcad#4183): Qt Core and OCCT's math.
target_sources(test_app PRIVATE tests/curve_on_face_insert.cpp commands/CurveOnFaceInsert.cpp
               commands/CurveOnFaceInsert.hpp commands/SketchNormal.cpp commands/SketchNormal.hpp)
