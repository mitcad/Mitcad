// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/knurl.rs (mitcad#4614): knurls.

#include <cstdint>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// The knurled body and the knurled bands alone (geometry::Knurled).
struct KnurlResult {
  std::shared_ptr<geometry::Shape> body;
  std::shared_ptr<geometry::Shape> band;
};

// geometry::knurl of the faces as the Rust side lists them.
std::shared_ptr<KnurlResult> knurl(rust::Str feature, const geometry::Shape& body, std::uint8_t form, double angle,
                                   rust::Slice<const rust::String> faces, rust::Slice<const std::uint32_t> teeth,
                                   rust::Slice<const double> depths, bool full_length, double length, double offset,
                                   bool high_end);

std::shared_ptr<geometry::Shape> knurled_body(const KnurlResult& result);
std::shared_ptr<geometry::Shape> knurled_band(const KnurlResult& result);

} // namespace mitcad::bridge
