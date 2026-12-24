// SPDX-License-Identifier: MIT
#include "ProfileFaces.hpp"

#include <cstddef>
#include <exception>
#include <memory>

#include <OSD_Parallel.hxx>
#include <Standard_Failure.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad {

std::vector<TopoDS_Shape> buildProfileFaces(const std::vector<rust::Box<PreparedProfile>>& prepared) {
  std::vector<TopoDS_Shape> faces(prepared.size());
  OSD_Parallel::For(
      0, static_cast<int>(prepared.size()),
      [&prepared, &faces](int at) {
        const auto i = static_cast<std::size_t>(at);
        try {
          const std::shared_ptr<geometry::Shape> built = prepared[i]->build();
          if (built) {
            faces[i] = built->occt();
          }
        } catch (const Standard_Failure&) {
        } catch (const std::exception&) {
        } catch (...) {
        }
      },
      prepared.size() < 2);
  return faces;
}

} // namespace mitcad
