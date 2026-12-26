# SPDX-License-Identifier: MIT
# The files and links the system opens wait while a design opens, in their
# order (mitcad#6763): plain Qt Widgets.
target_sources(test_app PRIVATE tests/file_open_filter.cpp files/FileOpenFilter.cpp files/FileOpenFilter.hpp
                                framework/BusyTurns.cpp framework/BusyTurns.hpp
                                framework/DeliveryWait.cpp framework/DeliveryWait.hpp
                                framework/ModelBusyDrop.hpp)
