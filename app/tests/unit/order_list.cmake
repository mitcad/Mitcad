# SPDX-License-Identifier: MIT
# The Bill of Materials' Order List… (mitcad#6166): the model's answer as the
# window's rows, its CSV with the part numbers' spaces and zeros and the
# count of what is left out, and the commands that keep a chosen article:
# plain Qt Core.
target_sources(test_app PRIVATE tests/order_list.cpp build/OrderList.cpp build/OrderList.hpp)
