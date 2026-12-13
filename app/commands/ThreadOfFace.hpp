// SPDX-License-Identifier: MIT
#pragma once

// The thread on a picked face (mitcad#4533, Measure's Thread row): the
// `threads` query's entry whose body and face are the pick's. A face a
// later feature split (a tapped hole through both walls of a tube, its
// wall in two pieces `…wall#0` and `…wall#1`) is a piece of the face the
// query names: its name is that face's with piece numbers after it.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace mitcad {

// Whether `face` is `threaded` or a piece of it (`threaded#k`, `#k#j`).
bool isFaceOrPiece(const QString& face, const QString& threaded);

// The entry of `threads` on `face` of `body` (or a piece of it); empty when
// none is.
QJsonObject threadOfFace(const QJsonArray& threads, const QString& body, const QString& face);

} // namespace mitcad
