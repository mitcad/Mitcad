// SPDX-License-Identifier: MIT
// Texture's own rows in its operation panel (docs/cam.md, "Texture"): rows or
// picked curves, Follow Surface, the Cut Depths and Lengths, Max Overlap,
// Variation, Angle, Boundary Offset, Seed and Skip Strokes in Air; and their
// values in the model's `texture` kind. The rows it shares with the other
// operations (its picks, tool, feeds, Top, Step Down, Stepover and heights)
// are camOperationCommand's.
#pragma once

#include "framework/Command.hpp"

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad::cam {

// Whether the strokes are rows over areas, not along the picked curves.
bool texturesRows(const CommandState& state);
// Whether they go down from the bodies' surfaces, not from Top.
bool texturesSurface(const CommandState& state);

// What a row's empty field shows (a length or a plain number), or its
// tooltip, for an Auto value's key.
using TextureText = std::function<QString(const CommandState&, const CommandContext&)>;
using TextureAuto = std::function<TextureText(const char* key, ValueKind kind)>;
using TextureSource = std::function<TextureText(const char* key)>;

void appendTextureRows(QVector<InputDef>& inputs, const TextureAuto& worked, const TextureSource& source);

// Reads a length, an angle or a number field: null when empty.
using TextureValue = std::function<QJsonValue(const char* id, ValueKind kind, const QString& label)>;

// The rows' values into the operation's `kind`, each written only when it is
// set, and the Seed; why not (at `input`) when that is no whole number.
void textureFields(const CommandState& state, const TextureValue& value, QJsonObject& kind, QString* why,
                   QString* input);

// A saved Texture's `kind` back into the rows; `load` sets a value's field.
void loadTexture(CommandState& state, const QJsonObject& kind,
                 const std::function<void(const char* id, const QJsonValue& value, ValueKind kind)>& load);

} // namespace mitcad::cam
