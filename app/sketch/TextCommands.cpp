// SPDX-License-Identifier: MIT
// What the Text tool and Edit Text send for a text's place, its wrap and
// its lines (mitcad#2029).
#include "TextCommands.hpp"

#include <algorithm>
#include <cmath>

#include <QChar>
#include <QJsonArray>
#include <QObject>

namespace mitcad::sketch {

NewText newText(const V2& from, const V2& to, bool framed, double height) {
  NewText placed;
  placed.from = from;
  placed.to = to;
  placed.framed = framed;
  placed.text.height = height;
  placed.text.at = from;
  if (framed) {
    placed.text.at = frameCorners(from, to, 0.0)[0];
    placed.text.frame = {QString(), QString(), QString()};
    placed.text.valign = QStringLiteral("top");
    placed.text.wrap = true;
  }
  return placed;
}

QString addedText(const NewText& text) {
  return text.answer.value(QStringLiteral("made")).toArray().first().toString();
}

std::array<V2, 4> frameCorners(const V2& from, const V2& to, double turn) {
  const V2 lo{std::min(from.x, to.x), std::min(from.y, to.y)};
  const V2 size{std::abs(to.x - from.x), std::abs(to.y - from.y)};
  const V2 u{std::cos(turn), std::sin(turn)};
  const V2 v{-u.y, u.x};
  return {lo, lo + u * size.x, lo + u * size.x + v * size.y, lo + v * size.y};
}

QString angleFieldText(double radians, bool solved) {
  double degrees = radians * 180.0 / 3.14159265358979323846;
  if (solved) {
    degrees = std::round(degrees * 1e6) / 1e6;
  }
  if (degrees == 0.0) {
    degrees = 0.0; // never "-0"
  }
  return QStringLiteral("%1 deg").arg(degrees, 0, 'g', 12);
}

void insertNewTextPlace(QJsonObject& cmd, const V2& from, const V2& to, bool framed, double turn) {
  if (!framed) {
    cmd.insert(QStringLiteral("at"), QJsonArray{from.x, from.y});
    return;
  }
  // The frame from its lower left corner; the text at its top, its lines
  // broken at spaces to the frame's width. The model takes a turned frame by
  // two opposite corners and the angle.
  const std::array<V2, 4> corners = frameCorners(from, to, turn);
  const V2 lo = corners[0];
  const V2 hi = turn == 0.0 ? V2{std::max(from.x, to.x), std::max(from.y, to.y)} : corners[2];
  cmd.insert(QStringLiteral("frame"), QJsonObject{{QStringLiteral("corner"), QJsonArray{lo.x, lo.y}},
                                                  {QStringLiteral("diagonal"), QJsonArray{hi.x, hi.y}}});
  cmd.insert(QStringLiteral("valign"), QStringLiteral("top"));
  cmd.insert(QStringLiteral("wrap"), true);
}

bool wrapInFrameShown(const TextData& text, bool onPath) {
  return !text.frame.isEmpty() && !onPath;
}

std::optional<bool> changedTextWrap(const TextData& text, bool onPath, bool checked) {
  if (!wrapInFrameShown(text, onPath) || checked == text.wrap) {
    return std::nullopt;
  }
  return checked;
}

QString textWithLineBreaks(const QString& typed) {
  QString text = typed;
  text.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
  text.replace(QLatin1Char('\r'), QLatin1Char('\n'));
  text.replace(QChar(QChar::LineSeparator), QLatin1Char('\n'));
  text.replace(QChar(QChar::ParagraphSeparator), QLatin1Char('\n'));
  return text;
}

void insertTextLayout(QJsonObject& cmd, const TextData& text, bool onPath, const TextLayoutInput& input) {
  // A field's expression, or its default where it is empty.
  const auto put = [&cmd](const char* key, const std::optional<QString>& value, double empty) {
    if (!value) {
      return;
    }
    if (value->trimmed().isEmpty()) {
      cmd.insert(QLatin1String(key), empty);
    } else {
      cmd.insert(QLatin1String(key), *value);
    }
  };
  if (!onPath) {
    put("line_spacing", input.lineSpacing, 0.0);
  }
  put("width_scale", input.widthScale, 100.0);
  if (wrapInFrameShown(text, onPath)) {
    put("frame_margin", input.frameMargin, 0.0);
    cmd.insert(QStringLiteral("fit_frame"), input.fitFrame);
  }
}

QString fittedHeightText(const TextData& text, double unitMillimetres, const QString& unit) {
  if (!text.fitFrame || text.heightUsed <= 0.0 || unitMillimetres <= 0.0) {
    return QString();
  }
  return QObject::tr("Made smaller to fit the frame: %1 %2 high")
      .arg(QString::number(text.heightUsed / unitMillimetres, 'g', 4), unit);
}

} // namespace mitcad::sketch
