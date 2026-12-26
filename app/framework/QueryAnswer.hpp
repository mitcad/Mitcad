// SPDX-License-Identifier: MIT
#pragma once

#include <QByteArray>
#include <QJsonValue>

namespace mitcad {

// A model query's answer with the JSON text it came as (mitcad#6624), for a
// reader that compares answers: the text is there already, and writing the
// parsed value again to compare it cost as much as reading it.
struct QueryAnswer {
  QJsonValue value;
  QByteArray text;
};

} // namespace mitcad
