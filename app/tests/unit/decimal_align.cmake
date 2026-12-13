# SPDX-License-Identifier: MIT
# Numbers on a shared decimal axis (mitcad#566; any view and model, mitcad#4540):
# the number split, the column layout and the delegate's placement; plain
# Qt Core and Widgets.
target_sources(test_app PRIVATE tests/decimal_align.cpp browser/DecimalAlign.cpp browser/DecimalAlign.hpp
               browser/DecimalAlignDelegate.cpp browser/DecimalAlignDelegate.hpp)
