// SPDX-License-Identifier: MIT
#pragma once

// The scene of mitcad-cli's final renders (render.cpp): `mitcad-cli render`
// and the MCP server's ray-traced model_render (mitcad#1489,
// mcp-raytrace.cpp) draw the same bodies with the same looks. The scene
// itself is the application's (app/render/DocumentScene.hpp, mitcad#5547),
// which renders a shot's Display State the same way.

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "mitcad_bridge/lib.h"
#include "render/DocumentScene.hpp"

namespace mitcad::cli {

// A query's answer without arguments.
QJsonValue renderQuery(const mitcad::Document& document, const QString& name);

// The bodies of `instances` (entries of the `instances` query) as placed,
// with their looks (render::documentScene), read from `document`.
using render::DocumentScene;
DocumentScene documentScene(const mitcad::Document& document, const QString& folder, const QJsonArray& instances);

// Behind the bodies: the render settings' colour, or the 3D view's default
// light gradient for the view's background.
void renderBackground(const QJsonObject& settings, QColor& top, QColor& bottom);

} // namespace mitcad::cli
