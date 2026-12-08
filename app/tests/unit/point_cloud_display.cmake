# SPDX-License-Identifier: MIT
# Point Cloud Display (mitcad#3533): a cloud's clip by a box, a slab about an
# origin, an inclined or a face's plane and the open sketch's placed plane,
# turned off and on, and its look, without changing the cloud: plain Qt Core
# and Gui.
target_sources(test_app PRIVATE tests/point_cloud_display.cpp view/PointCloudDisplay.cpp view/PointCloudDisplay.hpp
               view/PointClouds.cpp view/PointClouds.hpp)
