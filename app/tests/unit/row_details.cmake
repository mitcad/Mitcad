# SPDX-License-Identifier: MIT
# The designation and articles of a library component's size, and the size
# that a search or a star brings with a choice (mitcad#6923): plain Qt Core.
# library/PartOptions.cpp (part_options.cmake) is in test_app already.
target_sources(test_app PRIVATE tests/row_details.cpp library/RowDetails.cpp library/RowDetails.hpp
               library/SupplierPartsRequest.hpp)
