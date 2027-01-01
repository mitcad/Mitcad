# SPDX-License-Identifier: MIT
# A slow start (mitcad#8097): the log's line of its parts, whether the splash
# screen shows, the splash beside a dialog, and a second start's handover.
target_sources(test_app PRIVATE tests/startup.cpp framework/StartupTimes.cpp framework/StartupTimes.hpp
               framework/StartupSplash.cpp framework/StartupSplash.hpp cloud/StartupHandover.cpp
               cloud/StartupHandover.hpp cloud/CloudLinkData.cpp cloud/CloudLinkData.hpp)
target_link_libraries(test_app PRIVATE Qt6::Network)
