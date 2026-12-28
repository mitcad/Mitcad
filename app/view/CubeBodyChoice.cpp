// SPDX-License-Identifier: MIT
#include "CubeBodyChoice.hpp"

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonValue>
#include <QtLogging>

#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

#include "../framework/Command.hpp"
#include "../framework/ModelBusy.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

CubeBodyFound findCubeBody(const CommandContext& model, const QString& uid) {
  CubeBodyFound found;
  try {
    const QJsonArray bodies =
        model.query(QJsonObject{{QStringLiteral("query"), QStringLiteral("bodies")}}).toArray();
    for (const QJsonValue& value : bodies) {
      if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
        found.body = value.toObject();
        break;
      }
    }
    if (found.body.isEmpty()) {
      found.result = CubeBodyResult::NotInDesign;
      return found;
    }
    found.shape = model.bodyShape(uid);
    if (!found.shape || found.shape->occt().IsNull()) {
      qWarning().noquote() << "Orientation cube body not read: it has no shape";
      found.result = CubeBodyResult::NotRead;
      return found;
    }
    found.result = CubeBodyResult::Drawn;
  } catch (const std::exception& e) {
    found.result = cubeBodyReadFailure(e);
  }
  return found;
}

CubeBodyResult cubeBodyReadFailure(const std::exception& error) {
  qWarning().noquote() << "Orientation cube body not read:" << logname::text(error.what());
  return dynamic_cast<const ModelBusy*>(&error) != nullptr ? CubeBodyResult::Computing : CubeBodyResult::NotRead;
}

CubeBodyResult cubeBodyWithoutTriangles(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return CubeBodyResult::NotRead;
  }
  return TopExp_Explorer(shape, TopAbs_FACE).More() ? CubeBodyResult::NotDrawn : CubeBodyResult::NoFaces;
}

std::optional<CubeBodyNotice> cubeBodyNotice(CubeBodyResult result) {
  // In the context of the view's other texts about the cube's body.
  switch (result) {
  case CubeBodyResult::Drawn:
    return std::nullopt;
  case CubeBodyResult::Computing:
    return CubeBodyNotice{NoticeLevel::Error,
                          QCoreApplication::translate("mitcad::ViewController",
                                                      "The design is still being computed. Choose the body for the "
                                                      "orientation cube when it is done.")};
  case CubeBodyResult::NotInDesign:
    return CubeBodyNotice{NoticeLevel::Error,
                          QCoreApplication::translate("mitcad::ViewController",
                                                      "The chosen body is no longer in the design, so the orientation "
                                                      "cube stays as it is. Choose another body.")};
  case CubeBodyResult::NoFaces:
    return CubeBodyNotice{NoticeLevel::Error,
                          QCoreApplication::translate("mitcad::ViewController",
                                                      "The chosen body has no faces to draw, so the orientation cube "
                                                      "stays as it is. Choose another body.")};
  case CubeBodyResult::NotDrawn:
    return CubeBodyNotice{NoticeLevel::Error,
                          QCoreApplication::translate("mitcad::ViewController",
                                                      "The chosen body could not be drawn, so the orientation cube "
                                                      "stays as it is. Choose another body.")};
  case CubeBodyResult::NotRead:
    break;
  }
  return CubeBodyNotice{NoticeLevel::Error,
                        QCoreApplication::translate("mitcad::ViewController",
                                                    "The chosen body could not be read, so the orientation cube "
                                                    "stays as it is. Try again, or choose another body.")};
}

} // namespace mitcad
