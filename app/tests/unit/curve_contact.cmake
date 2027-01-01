# SPDX-License-Identifier: MIT
# The circle or arc that a drawn or dragged one comes to touch (mitcad#8098):
# plain plane geometry on the sketch model's data.
target_sources(test_app PRIVATE tests/curve_contact.cpp sketch/CurveContact.cpp sketch/CurveContact.hpp
                                sketch/SketchGeometry.cpp)
