# SPDX-License-Identifier: MIT
# The active component's origin (mitcad#3322): where the view draws and
# picks it and which origin items an input refuses, plain Qt Core over a
# DocumentSnapshot (whose sources document_snapshot.cmake gives test_app);
# BrowserPanel.cpp (browser_roles.cmake) uses it too. Under Isolate it
# follows browser/SketchPlace.cpp (mitcad#4478), which sketch_place.cmake
# gives test_app.
target_sources(test_app PRIVATE tests/component_origin.cpp browser/ComponentOrigin.cpp
               browser/ComponentOrigin.hpp)
