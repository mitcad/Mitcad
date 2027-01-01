// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QHash>
#include <QSet>
#include <QString>
#include <QStringList>

#include "../framework/Command.hpp"

namespace mitcad::build {

// The component each occurrence of the design places, by its path from the
// root ("O1/O4"), for several lookups in one pass over an unchanged design
// (mitcad#8052): the `components` query is asked and its tree gone through
// once, at the first lookup that needs it, however deep the paths are.
class OccurrenceComponents {
public:
  explicit OccurrenceComponents(const CommandContext& context) : m_context(context) {}

  // The components on a path, the outermost first, without the root's; a
  // step the design does not have is left out.
  QStringList along(const QString& path);
  // The innermost component on the path that is one of `among`; empty when
  // none is. Asks nothing when `among` or the path is empty.
  QString innermost(const QString& path, const QSet<QString>& among);

private:
  const QHash<QString, QString>& byPath();

  const CommandContext& m_context;
  std::optional<QHash<QString, QString>> m_byPath;
};

} // namespace mitcad::build
