# SPDX-License-Identifier: MIT
# Which graphics card a Windows start asks the drivers for (mitcad#2874):
# the decision only, plain Qt Core.
target_sources(test_app PRIVATE tests/gpu_preference.cpp platform/GpuPreference.cpp platform/GpuPreference.hpp)
