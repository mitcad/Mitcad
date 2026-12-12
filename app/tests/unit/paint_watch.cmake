# SPDX-License-Identifier: MIT
# The paint watch's window checks (mitcad#4349): Qt's rule for an opaque
# widget, the opaque widgets that cover all of a window (the Start page left
# blank over the 3D view on native Wayland), and the round of a repaint of
# the whole window. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/paint_watch.cpp framework/PaintWatch.cpp framework/PaintWatch.hpp)
# The watch connects to the 3D view's QOpenGLWidget::frameSwapped (none in
# the test).
target_link_libraries(test_app PRIVATE Qt6::OpenGLWidgets)
