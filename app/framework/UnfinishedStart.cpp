// SPDX-License-Identifier: MIT
#include "UnfinishedStart.hpp"

#include <QDebug>

#include "Unfinished.hpp"
#include "mitcad_bridge/appinfo.h"

namespace mitcad::unfinished {
namespace {

QStringList texts(const rust::Vec<rust::String>& values) {
  QStringList out;
  for (const rust::String& value : values) {
    out << QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
  }
  return out;
}

} // namespace

void start(bool experimental) {
  const appinfo::UnfinishedFields read = appinfo::unfinished_start(experimental);
  Hidden& own = state();
  own.experimental = experimental;
  own.shownByOption = texts(read.shown_by_option);
  own.features = texts(read.features);
  own.commands = texts(read.commands);
  own.tabs = texts(read.tabs);
  own.studyKinds = texts(read.study_kinds);
  qInfo().noquote() << QStringLiteral("Experimental: %1")
                           .arg(experimental              ? QStringLiteral("on")
                                : own.features.isEmpty() ? QStringLiteral("off, nothing hidden")
                                                         : QStringLiteral("off, hidden: %1")
                                                               .arg(own.features.join(QStringLiteral(", "))));
}

} // namespace mitcad::unfinished
