# SPDX-License-Identifier: MIT
# The Projects panel's Show Previews (mitcad#7411): the pictures found, read
# again after a save and missing, and the rows' icon; plain Qt Core and Gui
# (RecentDesigns is in test_app).
target_sources(test_app PRIVATE tests/design_previews.cpp projects/DesignPreviews.cpp projects/DesignPreviews.hpp)
