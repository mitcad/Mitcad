# SPDX-License-Identifier: MIT
# The far-to-near order of the image references drawn over one another
# (mitcad#8110): plain C++ on the images' corners.
target_sources(test_app PRIVATE tests/image_depth_order.cpp view/ImageDepthOrder.cpp view/ImageDepthOrder.hpp)
