# SPDX-License-Identifier: MIT
# The origin planes' names (mitcad#3284): the settings' load and save, the
# labels a person sees and the view's pick list; Qt Core. The Browser
# (BrowserPanel.cpp), the picked items' texts (CommandItemText.cpp) and the
# pick list (Selection.cpp), which test_app builds, call it too.
target_sources(test_app PRIVATE tests/origin_plane_names.cpp view/OriginPlaneNames.cpp view/OriginPlaneNames.hpp)
