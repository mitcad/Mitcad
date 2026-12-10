# SPDX-License-Identifier: MIT
# The newest finished render of a design window (mitcad#4089): shared by
# Render Image and the Render workspace's Output stage; plain Qt Core.
target_sources(test_app PRIVATE tests/last_render.cpp render/LastRender.cpp render/LastRender.hpp)
