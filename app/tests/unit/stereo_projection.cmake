# SPDX-License-Identifier: MIT
target_sources(test_app PRIVATE tests/stereo_projection.cpp view/StereoProjection.hpp)
target_link_libraries(test_app PRIVATE TKService)
