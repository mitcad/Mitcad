# SPDX-License-Identifier: MIT
# The render device list as Preferences and the diagnostics show it
# (mitcad#5527): the Automatic item's device in chooseDevice's order, the
# note's reasons when no GPU is listed. RenderDevice.cpp is Qt Core only.
target_sources(test_app PRIVATE tests/render_device_list.cpp
  render/RenderDevice.cpp render/RenderDevice.hpp)
