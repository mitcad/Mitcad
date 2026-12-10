# SPDX-License-Identifier: MIT
# The component picker's System choice from the mount frames' systems
# (mitcad#3997): plain Qt Core.
target_sources(test_app PRIVATE tests/mount_systems.cpp library/MountFrames.cpp library/MountFrames.hpp)
