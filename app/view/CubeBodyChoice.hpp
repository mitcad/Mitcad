// SPDX-License-Identifier: MIT
#pragma once

// What became of a body chosen as the orientation cube (Use Body as
// Orientation Cube…, ViewController::chooseCubeBody), and what a refused
// choice tells the user (mitcad#6510): an error with its own reason, so
// that "no faces to draw" is said only of a body without faces.
//
// Read by the unit test cube_body_choice.

#include <exception>
#include <memory>
#include <optional>

#include <QJsonObject>
#include <QString>

#include <TopoDS_Shape.hxx>

#include "../framework/NoticeLevel.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad {

class CommandContext;

enum class CubeBodyResult {
  Drawn,
  Computing,   // a job has the model, before the dialog opens or while the body is chosen
  NotInDesign, // the design does not list the body
  NotRead,     // it is listed, but its shape or its looks could not be read
  NoFaces,     // it was read and has no faces
  NotDrawn,    // it has faces, but they gave no triangles, or meshing them failed
};

// A body as the design has it now: its entry of the `bodies` query and its
// shape. `result` is Drawn when both are there to be drawn, else why not.
struct CubeBodyFound {
  CubeBodyResult result = CubeBodyResult::NotRead;
  QJsonObject body;
  std::shared_ptr<geometry::Shape> shape;
};

// Finds the body in the design; throws nothing the model throws.
CubeBodyFound findCubeBody(const CommandContext& model, const QString& uid);

// The result when reading the body threw `error`, which goes to the log.
CubeBodyResult cubeBodyReadFailure(const std::exception& error);

// Why a shape that was read gave nothing to draw.
CubeBodyResult cubeBodyWithoutTriangles(const TopoDS_Shape& shape);

struct CubeBodyNotice {
  NoticeLevel level = NoticeLevel::Error;
  QString message;
};

// What the user is told of a choice with this result; nothing when the body
// was drawn.
std::optional<CubeBodyNotice> cubeBodyNotice(CubeBodyResult result);

} // namespace mitcad
