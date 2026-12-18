// SPDX-License-Identifier: MIT
// Movement levels of components (mitcad#5279; MovementLevels.hpp).
#include "MovementLevels.hpp"

#include <QCoreApplication>

// Every text in the context of the class, mitcad::MovementLevels, written
// out at each call so that lupdate files them there too.
namespace mitcad {

QString movementLevelId(MovementLevel level) {
  switch (level) {
  case MovementLevel::Play:
    return QStringLiteral("play");
  case MovementLevel::Joints:
    return QStringLiteral("joints");
  case MovementLevel::Full:
    break;
  }
  return QStringLiteral("full");
}

std::optional<MovementLevel> movementLevelFromId(const QString& id) {
  if (id == QLatin1String("play")) {
    return MovementLevel::Play;
  }
  if (id == QLatin1String("joints")) {
    return MovementLevel::Joints;
  }
  if (id == QLatin1String("full") || id == QLatin1String("free")) {
    return MovementLevel::Full;
  }
  return std::nullopt;
}

MovementLevel movementLevelOfPolicy(const QString& movement) {
  if (movement == QLatin1String("play")) {
    return MovementLevel::Play;
  }
  if (movement == QLatin1String("joints")) {
    return MovementLevel::Joints;
  }
  return MovementLevel::Full;
}

QString movementLevelName(MovementLevel level) {
  switch (level) {
  case MovementLevel::Play:
    return QCoreApplication::translate("mitcad::MovementLevels", "Play");
  case MovementLevel::Joints:
    return QCoreApplication::translate("mitcad::MovementLevels", "Joints");
  case MovementLevel::Full:
    break;
  }
  return QCoreApplication::translate("mitcad::MovementLevels", "Full");
}

QString movementLevelCommand(MovementLevel level) {
  return QStringLiteral("assemble.mode_") + movementLevelId(level);
}

QString movementLevelDescription(MovementLevel level) {
  switch (level) {
  case MovementLevel::Play:
    return QCoreApplication::translate(
        "mitcad::MovementLevels",
        "Drag components to try them out, also along their joints; the window keeps no change");
  case MovementLevel::Joints:
    return QCoreApplication::translate(
        "mitcad::MovementLevels",
        "Changes are kept; components move only along their joints, assembly constraints and rigid groups");
  case MovementLevel::Full:
    break;
  }
  return QCoreApplication::translate("mitcad::MovementLevels", "Components move freely: Move/Copy, drags and poses");
}

MovementLevel MovementLevels::ceiling() const {
  if (m_readOnly) {
    return MovementLevel::Play;
  }
  return m_policy;
}

bool MovementLevels::setLimits(bool readOnly, MovementLevel policy) {
  const MovementLevel before = level();
  m_readOnly = readOnly;
  m_policy = policy;
  return level() != before;
}

bool MovementLevels::choose(MovementLevel level) {
  if (level > m_policy) {
    return false; // the policy keeps it out: not taken
  }
  const MovementLevel before = this->level();
  m_chosen = level;
  return this->level() != before;
}

MovementLevel MovementLevels::next() const {
  const int now = static_cast<int>(level());
  for (int step = 1; step <= 3; ++step) {
    const auto candidate = static_cast<MovementLevel>((now + step) % 3);
    if (allowed(candidate)) {
      return candidate;
    }
  }
  return level();
}

QString MovementLevels::refusal(MovementLevel level) const {
  if (allowed(level)) {
    return QString();
  }
  if (level > m_policy) {
    return m_policy == MovementLevel::Play
               ? QCoreApplication::translate(
                     "mitcad::MovementLevels",
                     "The design policy keeps no moves of components: they can only be posed (Design Policy…)")
               : QCoreApplication::translate(
                     "mitcad::MovementLevels",
                     "The design policy lets components move only along their joints (Design Policy…)");
  }
  return QCoreApplication::translate("mitcad::MovementLevels",
                                     "The design is open read-only: start editing to keep changes");
}

QString MovementLevels::indicatorText() const {
  if (level() == MovementLevel::Full) {
    return QString();
  }
  return QCoreApplication::translate("mitcad::MovementLevels", "Mode: %1").arg(movementLevelName(level()));
}

} // namespace mitcad
