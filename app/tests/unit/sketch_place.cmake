# SPDX-License-Identifier: MIT
# Where a component's finished sketch is drawn and picked (mitcad#4455):
# where it was made, inside the isolation, plain Qt Core over a
# DocumentSnapshot (whose sources document_snapshot.cmake gives test_app).
target_sources(test_app PRIVATE tests/sketch_place.cpp browser/SketchPlace.cpp browser/SketchPlace.hpp)
