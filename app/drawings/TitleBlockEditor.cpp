// SPDX-License-Identifier: MIT
#include "TitleBlockEditor.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::drawings {
namespace {

// The smallest block, mm.
constexpr double kMinBlock = 5.0;

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return {a.at(0).toDouble(), a.at(1).toDouble()};
}

QJsonArray arrayOf(const QPointF& p) { return QJsonArray{p.x(), p.y()}; }

// A cell's or an image's box from its `at` and `size`.
QRectF boxFrom(const QJsonObject& json) {
  const QPointF at = pointOf(json.value(QStringLiteral("at")));
  const QPointF size = pointOf(json.value(QStringLiteral("size")));
  return {at.x(), at.y(), size.x(), size.y()};
}

double segmentDistance(const QPointF& p, const QLineF& line) {
  const QPointF d = line.p2() - line.p1();
  const double length2 = d.x() * d.x() + d.y() * d.y();
  double t = 0.0;
  if (length2 > 0.0) {
    t = std::clamp(((p.x() - line.x1()) * d.x() + (p.y() - line.y1()) * d.y()) / length2, 0.0, 1.0);
  }
  const QPointF nearest = line.p1() + d * t;
  return std::hypot(p.x() - nearest.x(), p.y() - nearest.y());
}

// `value` no less than `low` and no more than `high` (`high` winning when
// they cross: an item already outside a block made smaller).
double bounded(double value, double low, double high) { return std::min(std::max(value, low), high); }

QString number(double value) { return QString::number(value, 'g', 6); }

QString pointText(const QPointF& p) { return QStringLiteral("%1,%2").arg(number(p.x()), number(p.y())); }

} // namespace

std::optional<TitleBlockEditor> TitleBlockEditor::fromSheet(const QJsonObject& sheet) {
  const QJsonObject layout = sheet.value(QStringLiteral("title_block_layout")).toObject();
  const QJsonArray frame = sheet.value(QStringLiteral("frame")).toArray();
  if (layout.isEmpty() || frame.size() != 2) {
    return std::nullopt;
  }
  TitleBlockEditor editor;
  editor.m_layout = layout;
  editor.m_width = std::max(kMinBlock, layout.value(QStringLiteral("width")).toDouble());
  editor.m_height = std::max(kMinBlock, layout.value(QStringLiteral("height")).toDouble());
  editor.m_right = pointOf(frame.at(1)).x();
  editor.m_bottom = pointOf(frame.at(0)).y();
  // What the template draws (mitcad#2325); the simple block has no
  // template and draws both.
  const QJsonObject own = sheet.value(QStringLiteral("template")).toObject();
  editor.m_showFrame = own.value(QStringLiteral("show_frame")).toBool(true);
  editor.m_showTitleBlock = own.value(QStringLiteral("show_title_block")).toBool(true);
  // Its frame marked with zones (mitcad#6959).
  editor.m_zones = own.value(QStringLiteral("zones")).toBool(false);
  // Its revision table (mitcad#5159): the template's, the ISO copy's for
  // the simple block; its columns MitCad's while it gives none, a width
  // it leaves out MitCad's (the description's the rest).
  const QJsonValue table = sheet.value(QStringLiteral("revision_table_layout"));
  editor.m_revisionColumns = defaultRevisionColumns();
  if (table.isObject()) {
    const QJsonObject tableLayout = table.toObject();
    editor.m_revisionTable = true;
    editor.m_revisionLayout = tableLayout;
    editor.m_revisionRows = std::clamp(tableLayout.value(QStringLiteral("rows")).toInt(4), 1, 50);
    // Where it is drawn (mitcad#6259), left out above the title block.
    editor.m_revisionPlace = tableLayout.value(QStringLiteral("place")).toString(editor.m_revisionPlace);
    const QJsonArray columns = tableLayout.value(QStringLiteral("columns")).toArray();
    if (columns.size() == editor.m_revisionColumns.size()) {
      editor.m_revisionColumnsOwn = true;
      for (int i = 0; i < static_cast<int>(columns.size()); ++i) {
        const QJsonObject entry = columns.at(i).toObject();
        RevisionTableColumn& column = editor.m_revisionColumns[i];
        column.heading = entry.value(QStringLiteral("heading")).toString();
        column.width = entry.value(QStringLiteral("width")).toDouble(column.width);
      }
    }
  }
  // A line is its four numbers (thin and continuous), or an object with
  // its points and its own Width, Pattern and Pattern Scale (mitcad#6007).
  for (const QJsonValue& value : layout.value(QStringLiteral("lines")).toArray()) {
    const QJsonObject styled = value.toObject();
    const QJsonArray l = value.isObject() ? styled.value(QStringLiteral("points")).toArray() : value.toArray();
    editor.m_lines.append(QLineF(l.at(0).toDouble(), l.at(1).toDouble(), l.at(2).toDouble(), l.at(3).toDouble()));
    BlockLineStyle style;
    if (value.isObject()) {
      style.width = styled.value(QStringLiteral("width")).toString(style.width);
      style.pattern = styled.value(QStringLiteral("pattern")).toString(style.pattern);
      style.patternScale = styled.value(QStringLiteral("pattern_scale")).toDouble(1.0);
    }
    editor.m_lineStyles.append(style);
  }
  for (const QJsonValue& value : layout.value(QStringLiteral("fields")).toArray()) {
    const QJsonObject f = value.toObject();
    BlockField field;
    field.label = f.value(QStringLiteral("label")).toString();
    field.text = f.value(QStringLiteral("text")).toString();
    field.cell = boxFrom(f);
    field.height = f.value(QStringLiteral("height")).toDouble(0.0);
    field.labelHeight = f.value(QStringLiteral("label_height")).toDouble(0.0);
    field.align = fieldAlignOf(f.value(QStringLiteral("align")).toString());
    field.style = fieldStyleOf(f.value(QStringLiteral("style")).toObject());
    field.labelStyle = fieldStyleOf(f.value(QStringLiteral("label_style")).toObject());
    editor.m_fields.append(field);
  }
  // The template's own properties (mitcad#4505).
  for (const QJsonValue& value : own.value(QStringLiteral("properties")).toArray()) {
    const QJsonObject p = value.toObject();
    editor.m_properties.append(
        BlockProperty{p.value(QStringLiteral("name")).toString(), p.value(QStringLiteral("default")).toString()});
  }
  for (const QJsonValue& value : layout.value(QStringLiteral("images")).toArray()) {
    const QJsonObject i = value.toObject();
    BlockImage image;
    image.box = boxFrom(i);
    image.data = i.value(QStringLiteral("data")).toString();
    image.format = titleBlockImageFormat(QByteArray::fromBase64(image.data.toLatin1()));
    editor.m_images.append(image);
  }
  return editor;
}

QJsonObject TitleBlockEditor::toJson() const {
  QJsonObject out = m_layout;
  out.insert(QStringLiteral("width"), m_width);
  out.insert(QStringLiteral("height"), m_height);
  // A plain line as its four numbers, as before; one of a style of its own
  // as an object with what it has of its own (mitcad#6007), as the model
  // writes it.
  QJsonArray lines;
  for (int i = 0; i < static_cast<int>(m_lines.size()); ++i) {
    const QLineF& l = m_lines.at(i);
    const QJsonArray points{l.x1(), l.y1(), l.x2(), l.y2()};
    const BlockLineStyle style = i < static_cast<int>(m_lineStyles.size()) ? m_lineStyles.at(i) : BlockLineStyle();
    if (style.plain()) {
      lines.append(points);
      continue;
    }
    QJsonObject line{{QStringLiteral("points"), points}};
    if (style.width != QStringLiteral("thin")) {
      line.insert(QStringLiteral("width"), style.width);
    }
    if (style.pattern != QStringLiteral("continuous")) {
      line.insert(QStringLiteral("pattern"), style.pattern);
    }
    if (style.patternScale != 1.0) {
      line.insert(QStringLiteral("pattern_scale"), style.patternScale);
    }
    lines.append(line);
  }
  QJsonArray fields;
  for (const BlockField& f : m_fields) {
    QJsonObject field{{QStringLiteral("text"), f.text},
                      {QStringLiteral("at"), arrayOf(f.cell.topLeft())},
                      {QStringLiteral("size"), QJsonArray{f.cell.width(), f.cell.height()}}};
    if (!f.label.isEmpty()) {
      field.insert(QStringLiteral("label"), f.label);
    }
    if (f.height > 0.0) {
      field.insert(QStringLiteral("height"), f.height);
    }
    // Left out as the model leaves them out (mitcad#4505), so that a
    // field without them reads as before.
    if (f.labelHeight > 0.0) {
      field.insert(QStringLiteral("label_height"), f.labelHeight);
    }
    if (f.align != FieldAlign::Left) {
      field.insert(QStringLiteral("align"), fieldAlignName(f.align));
    }
    // Normal left out as the model leaves it out (mitcad#5430).
    if (!f.style.normal()) {
      field.insert(QStringLiteral("style"), fieldStyleJson(f.style));
    }
    if (!f.labelStyle.normal()) {
      field.insert(QStringLiteral("label_style"), fieldStyleJson(f.labelStyle));
    }
    fields.append(field);
  }
  QJsonArray images;
  for (const BlockImage& i : m_images) {
    images.append(QJsonObject{{QStringLiteral("at"), arrayOf(i.box.topLeft())},
                              {QStringLiteral("size"), QJsonArray{i.box.width(), i.box.height()}},
                              {QStringLiteral("data"), i.data}});
  }
  out.insert(QStringLiteral("lines"), lines);
  out.insert(QStringLiteral("fields"), fields);
  out.insert(QStringLiteral("images"), images);
  return out;
}

void TitleBlockEditor::setSize(double w, double h) {
  const double newWidth = std::max(kMinBlock, w);
  const double newHeight = std::max(kMinBlock, h);
  if (newWidth != m_width || newHeight != m_height) {
    m_width = newWidth;
    m_height = newHeight;
    m_changed = true;
  }
}

QPointF TitleBlockEditor::origin() const { return {m_right - m_width, m_bottom}; }

void TitleBlockEditor::setGrid(double step) {
  // 0: Off (mitcad#4505).
  if (step >= 0.0 && std::isfinite(step)) {
    m_grid = step;
  }
}

QPointF TitleBlockEditor::clampedPoint(const QPointF& block) const {
  return {std::clamp(block.x(), 0.0, m_width), std::clamp(block.y(), 0.0, m_height)};
}

QPointF TitleBlockEditor::onGrid(const QPointF& block) const {
  if (m_grid <= 0.0) {
    return clampedPoint(block);
  }
  return clampedPoint(QPointF(std::round(block.x() / m_grid) * m_grid, std::round(block.y() / m_grid) * m_grid));
}

QPointF TitleBlockEditor::snapped(const QPointF& sheet) const { return onGrid(toBlock(sheet)); }

bool TitleBlockEditor::isDragged(Kind kind, int index) const {
  return m_moving && kind == m_selectedKind && index == m_selectedIndex;
}

std::optional<QPointF> TitleBlockEditor::nearPoint(const QPointF& block, double reach) const {
  if (!(reach > 0.0)) {
    return std::nullopt;
  }
  std::optional<QPointF> best;
  double nearest = reach;
  const auto offer = [&](const QPointF& p) {
    const double d = std::hypot(p.x() - block.x(), p.y() - block.y());
    if (d <= nearest) {
      nearest = d;
      best = p;
    }
  };
  const auto corners = [&](const QRectF& box) {
    offer(box.topLeft());
    offer(box.topRight());
    offer(box.bottomLeft());
    offer(box.bottomRight());
  };
  for (int i = 0; i < static_cast<int>(m_lines.size()); ++i) {
    if (!isDragged(Kind::Line, i)) {
      offer(m_lines.at(i).p1());
      offer(m_lines.at(i).p2());
    }
  }
  for (int i = 0; i < static_cast<int>(m_fields.size()); ++i) {
    if (!isDragged(Kind::Field, i)) {
      corners(m_fields.at(i).cell);
    }
  }
  for (int i = 0; i < static_cast<int>(m_images.size()); ++i) {
    if (!isDragged(Kind::Image, i)) {
      corners(m_images.at(i).box);
    }
  }
  corners(QRectF(0.0, 0.0, m_width, m_height));
  return best;
}

// The edges a point snaps to across one axis: `across` is the point's
// coordinate on that axis, `along` on the other; an edge is at `at` on the
// first axis and spans `low` to `high` on the other.
namespace {
struct EdgeSearch {
  double across;
  double along;
  double reach;
  std::optional<double> best;
  double nearest;
  void offer(double at, double low, double high) {
    if (along < std::min(low, high) - reach || along > std::max(low, high) + reach) {
      return;
    }
    const double d = std::abs(at - across);
    if (d <= nearest) {
      nearest = d;
      best = at;
    }
  }
};
} // namespace

std::optional<double> TitleBlockEditor::nearEdgeX(const QPointF& block, double reach) const {
  if (!(reach > 0.0)) {
    return std::nullopt;
  }
  EdgeSearch s{block.x(), block.y(), reach, std::nullopt, reach};
  for (int i = 0; i < static_cast<int>(m_lines.size()); ++i) {
    const QLineF& l = m_lines.at(i);
    if (!isDragged(Kind::Line, i) && std::abs(l.x1() - l.x2()) < 1e-9) {
      s.offer(l.x1(), l.y1(), l.y2());
    }
  }
  const auto sides = [&s](const QRectF& box) {
    s.offer(box.left(), box.top(), box.bottom());
    s.offer(box.right(), box.top(), box.bottom());
  };
  for (int i = 0; i < static_cast<int>(m_fields.size()); ++i) {
    if (!isDragged(Kind::Field, i)) {
      sides(m_fields.at(i).cell);
    }
  }
  for (int i = 0; i < static_cast<int>(m_images.size()); ++i) {
    if (!isDragged(Kind::Image, i)) {
      sides(m_images.at(i).box);
    }
  }
  sides(QRectF(0.0, 0.0, m_width, m_height));
  return s.best;
}

std::optional<double> TitleBlockEditor::nearEdgeY(const QPointF& block, double reach) const {
  if (!(reach > 0.0)) {
    return std::nullopt;
  }
  EdgeSearch s{block.y(), block.x(), reach, std::nullopt, reach};
  for (int i = 0; i < static_cast<int>(m_lines.size()); ++i) {
    const QLineF& l = m_lines.at(i);
    if (!isDragged(Kind::Line, i) && std::abs(l.y1() - l.y2()) < 1e-9) {
      s.offer(l.y1(), l.x1(), l.x2());
    }
  }
  // A box's bottom is its `top()` (y up), its top its `bottom()`.
  const auto sides = [&s](const QRectF& box) {
    s.offer(box.top(), box.left(), box.right());
    s.offer(box.bottom(), box.left(), box.right());
  };
  for (int i = 0; i < static_cast<int>(m_fields.size()); ++i) {
    if (!isDragged(Kind::Field, i)) {
      sides(m_fields.at(i).cell);
    }
  }
  for (int i = 0; i < static_cast<int>(m_images.size()); ++i) {
    if (!isDragged(Kind::Image, i)) {
      sides(m_images.at(i).box);
    }
  }
  sides(QRectF(0.0, 0.0, m_width, m_height));
  return s.best;
}

QPointF TitleBlockEditor::snappedBlock(const QPointF& raw, double reach) const {
  const QPointF block = clampedPoint(raw);
  if (const std::optional<QPointF> p = nearPoint(block, reach)) {
    return clampedPoint(*p);
  }
  QPointF out = onGrid(block);
  if (const std::optional<double> x = nearEdgeX(block, reach)) {
    out.setX(*x);
  }
  if (const std::optional<double> y = nearEdgeY(block, reach)) {
    out.setY(*y);
  }
  return clampedPoint(out);
}

QPointF TitleBlockEditor::snappedNear(const QPointF& sheet, double reach) const {
  return snappedBlock(toBlock(sheet), reach);
}

double TitleBlockEditor::minimumSide() const { return m_grid > 0.0 ? m_grid : 0.5; }

QVector<std::pair<BlockHandle, QPointF>> TitleBlockEditor::handles() const {
  QVector<std::pair<BlockHandle, QPointF>> out;
  if (m_tool != Tool::Select || !selectionValid()) {
    return out;
  }
  if (m_selectedKind == Kind::Line) {
    const QLineF& l = m_lines.at(m_selectedIndex);
    out.append({BlockHandle::LineStart, l.p1()});
    out.append({BlockHandle::LineEnd, l.p2()});
    return out;
  }
  const QRectF box = m_selectedKind == Kind::Field ? m_fields.at(m_selectedIndex).cell : m_images.at(m_selectedIndex).box;
  // y up: the box's `top()` is its bottom.
  const double l = box.left();
  const double r = box.right();
  const double b = box.top();
  const double t = box.bottom();
  const double mx = (l + r) / 2.0;
  const double my = (b + t) / 2.0;
  out.append({BlockHandle::BottomLeft, QPointF(l, b)});
  out.append({BlockHandle::BottomRight, QPointF(r, b)});
  out.append({BlockHandle::TopLeft, QPointF(l, t)});
  out.append({BlockHandle::TopRight, QPointF(r, t)});
  out.append({BlockHandle::Left, QPointF(l, my)});
  out.append({BlockHandle::Right, QPointF(r, my)});
  out.append({BlockHandle::Bottom, QPointF(mx, b)});
  out.append({BlockHandle::Top, QPointF(mx, t)});
  return out;
}

BlockHandle TitleBlockEditor::handleAt(const QPointF& block, double reach) const {
  BlockHandle best = BlockHandle::None;
  double nearest = reach;
  for (const auto& [handle, at] : handles()) {
    const double d = std::hypot(at.x() - block.x(), at.y() - block.y());
    if (d <= nearest) {
      nearest = d;
      best = handle;
    }
  }
  return best;
}

void TitleBlockEditor::setTool(Tool next) {
  m_tool = next;
  m_first.reset();
  m_moving = false;
  m_handle = BlockHandle::None;
}

void TitleBlockEditor::setPendingImage(const QString& base64, const QString& format) {
  m_pendingData = base64;
  m_pendingFormat = format;
  setTool(Tool::Image);
}

void TitleBlockEditor::select(Kind kind, int index) {
  const int count = kind == Kind::Line    ? static_cast<int>(m_lines.size())
                    : kind == Kind::Field ? static_cast<int>(m_fields.size())
                    : kind == Kind::Image ? static_cast<int>(m_images.size())
                                          : 0;
  if (index < 0 || index >= count) {
    kind = Kind::None;
    index = -1;
  }
  // The item moved so far goes back before the selection leaves it
  // (mitcad#4402).
  if (m_moving && (kind != m_selectedKind || index != m_selectedIndex)) {
    cancelMove();
  }
  m_selectedKind = kind;
  m_selectedIndex = index;
}

bool TitleBlockEditor::selectionValid() const {
  const int count = m_selectedKind == Kind::Line    ? static_cast<int>(m_lines.size())
                    : m_selectedKind == Kind::Field ? static_cast<int>(m_fields.size())
                    : m_selectedKind == Kind::Image ? static_cast<int>(m_images.size())
                                                    : 0;
  return m_selectedIndex >= 0 && m_selectedIndex < count;
}

void TitleBlockEditor::cancelMove() {
  if (m_moving && selectionValid()) {
    if (m_selectedKind == Kind::Line) {
      m_lines[m_selectedIndex] = m_lineBefore;
    } else if (m_selectedKind == Kind::Field) {
      m_fields[m_selectedIndex].cell = m_boxBefore;
    } else {
      m_images[m_selectedIndex].box = m_boxBefore;
    }
  }
  m_moving = false;
  m_moved = false;
  m_handle = BlockHandle::None;
}

QRectF TitleBlockEditor::boxOf(const QPointF& a, const QPointF& b) const {
  return QRectF(QPointF(std::min(a.x(), b.x()), std::min(a.y(), b.y())),
                QPointF(std::max(a.x(), b.x()), std::max(a.y(), b.y())));
}

std::pair<TitleBlockEditor::Kind, int> TitleBlockEditor::itemAt(const QPointF& block, double reach) const {
  // A line before what it crosses: it is the thinnest.
  int best = -1;
  double nearest = reach;
  for (int i = 0; i < static_cast<int>(m_lines.size()); ++i) {
    const double d = segmentDistance(block, m_lines.at(i));
    if (d <= nearest) {
      nearest = d;
      best = i;
    }
  }
  if (best >= 0) {
    return {Kind::Line, best};
  }
  for (int i = static_cast<int>(m_images.size()) - 1; i >= 0; --i) {
    if (m_images.at(i).box.contains(block)) {
      return {Kind::Image, i};
    }
  }
  // The smallest cell under it.
  double smallest = std::numeric_limits<double>::max();
  for (int i = 0; i < static_cast<int>(m_fields.size()); ++i) {
    const QRectF cell = m_fields.at(i).cell;
    const double area = cell.width() * cell.height();
    if (cell.contains(block) && area < smallest) {
      smallest = area;
      best = i;
    }
  }
  if (best >= 0) {
    return {Kind::Field, best};
  }
  return {Kind::None, -1};
}

QString TitleBlockEditor::press(const QPointF& sheet, double reach) {
  m_reach = reach > 0.0 && std::isfinite(reach) ? reach : 0.0;
  if (m_tool == Tool::Select) {
    const QPointF at = snapped(sheet);
    m_pointer = at;
    // A handle of the selected item first (mitcad#4505): its resize.
    const BlockHandle handle = handleAt(toBlock(sheet), m_reach);
    if (handle != BlockHandle::None) {
      m_moving = true;
      m_moved = false;
      m_handle = handle;
      m_moveFrom = at;
      m_moveFromRaw = toBlock(sheet);
      if (m_selectedKind == Kind::Line) {
        m_lineBefore = m_lines.at(m_selectedIndex);
      } else if (m_selectedKind == Kind::Field) {
        m_boxBefore = m_fields.at(m_selectedIndex).cell;
      } else {
        m_boxBefore = m_images.at(m_selectedIndex).box;
      }
      const QString what = m_selectedKind == Kind::Line    ? QStringLiteral("line")
                           : m_selectedKind == Kind::Field ? QStringLiteral("field")
                                                           : QStringLiteral("image");
      return QStringLiteral("%1 %2 handle %3").arg(what).arg(m_selectedIndex + 1).arg(titleBlockHandleName(handle));
    }
    const auto [kind, index] = itemAt(clampedPoint(toBlock(sheet)), reach);
    select(kind, index);
    if (kind == Kind::None) {
      return QStringLiteral("nothing selected");
    }
    m_moving = true;
    m_moved = false;
    m_handle = BlockHandle::None;
    m_moveFrom = at;
    m_moveFromRaw = toBlock(sheet);
    if (kind == Kind::Line) {
      m_lineBefore = m_lines.at(index);
    } else if (kind == Kind::Field) {
      m_boxBefore = m_fields.at(index).cell;
    } else {
      m_boxBefore = m_images.at(index).box;
    }
    const QString what = kind == Kind::Line    ? QStringLiteral("line")
                         : kind == Kind::Field ? QStringLiteral("field")
                                               : QStringLiteral("image");
    return QStringLiteral("%1 %2 selected").arg(what).arg(index + 1);
  }
  if (m_tool == Tool::Image && !hasPendingImage()) {
    m_pointer = snapped(sheet);
    return QStringLiteral("no image chosen");
  }
  // On the grid, or on an item's point or edge within reach (mitcad#4505).
  const QPointF at = snappedNear(sheet, m_reach);
  m_pointer = at;
  if (!m_first) {
    m_first = at;
    return QStringLiteral("first point %1").arg(pointText(at));
  }
  const QPointF first = *m_first;
  m_first.reset();
  if (m_tool == Tool::Line) {
    if (first == at) {
      return QStringLiteral("line of no length");
    }
    m_lines.append(QLineF(first, at));
    // In the Line tool's Width, Pattern and Pattern Scale (mitcad#6007).
    m_lineStyles.append(m_lineStyle);
    m_changed = true;
    select(Kind::Line, static_cast<int>(m_lines.size()) - 1);
    return QStringLiteral("line added: %1 %2").arg(pointText(first), pointText(at));
  }
  const QRectF box = boxOf(first, at);
  if (box.width() <= 0.0 || box.height() <= 0.0) {
    return m_tool == Tool::Field ? QStringLiteral("field of no size") : QStringLiteral("image of no size");
  }
  if (m_tool == Tool::Field) {
    BlockField field;
    field.cell = box;
    m_fields.append(field);
    m_changed = true;
    select(Kind::Field, static_cast<int>(m_fields.size()) - 1);
    m_tool = Tool::Select;
    return QStringLiteral("field added: %1 %2x%3").arg(pointText(box.topLeft()), number(box.width()),
                                                         number(box.height()));
  }
  BlockImage image;
  image.box = box;
  image.data = m_pendingData;
  image.format = m_pendingFormat;
  m_images.append(image);
  m_pendingData.clear();
  m_pendingFormat.clear();
  m_changed = true;
  select(Kind::Image, static_cast<int>(m_images.size()) - 1);
  m_tool = Tool::Select;
  return QStringLiteral("image added: %1 %2 %3x%4")
      .arg(image.format, pointText(box.topLeft()), number(box.width()), number(box.height()));
}

void TitleBlockEditor::moveTo(const QPointF& sheet, double reach) {
  if (reach >= 0.0 && std::isfinite(reach)) {
    m_reach = reach;
  }
  // Where a click of a tool would go: snapped to the items as the click
  // is (mitcad#4505).
  m_pointer = m_tool == Tool::Select ? snapped(sheet) : snappedNear(sheet, m_reach);
  if (!m_moving) {
    return;
  }
  // Nothing (left) to move: the move ends (mitcad#4402).
  if (!selectionValid()) {
    m_moving = false;
    m_moved = false;
    m_handle = BlockHandle::None;
    return;
  }
  // A resize (mitcad#4505): the end or the sides of the handle to the
  // pointer, snapped as a click (the item itself left out), the item at
  // least a grid step a side.
  if (m_handle != BlockHandle::None) {
    const QPointF to = snappedBlock(toBlock(sheet), m_reach);
    if (m_selectedKind == Kind::Line) {
      QLineF line = m_lineBefore;
      if (m_handle == BlockHandle::LineStart) {
        line.setP1(to);
      } else {
        line.setP2(to);
      }
      // An end on the other one: the line as it was last.
      if (line.p1() != line.p2()) {
        m_lines[m_selectedIndex] = line;
      }
      m_moved = m_lines.at(m_selectedIndex) != m_lineBefore;
      return;
    }
    const QRectF& before = m_boxBefore;
    // y up: a box's `top()` is its bottom.
    double left = before.left();
    double right = before.right();
    double bottom = before.top();
    double top = before.bottom();
    const double side = minimumSide();
    const BlockHandle h = m_handle;
    if (h == BlockHandle::Left || h == BlockHandle::BottomLeft || h == BlockHandle::TopLeft) {
      left = std::max(0.0, std::min(to.x(), right - side));
    }
    if (h == BlockHandle::Right || h == BlockHandle::BottomRight || h == BlockHandle::TopRight) {
      right = std::min(m_width, std::max(to.x(), left + side));
    }
    if (h == BlockHandle::Bottom || h == BlockHandle::BottomLeft || h == BlockHandle::BottomRight) {
      bottom = std::max(0.0, std::min(to.y(), top - side));
    }
    if (h == BlockHandle::Top || h == BlockHandle::TopLeft || h == BlockHandle::TopRight) {
      top = std::min(m_height, std::max(to.y(), bottom + side));
    }
    const QRectF box(QPointF(left, bottom), QPointF(right, top));
    if (box.width() > 0.0 && box.height() > 0.0) {
      if (m_selectedKind == Kind::Field) {
        m_fields[m_selectedIndex].cell = box;
      } else {
        m_images[m_selectedIndex].box = box;
      }
    }
    m_moved = (m_selectedKind == Kind::Field ? m_fields.at(m_selectedIndex).cell
                                             : m_images.at(m_selectedIndex).box) != before;
    return;
  }
  // By whole grid steps (or as the pointer goes with the grid off),
  // kept inside the block; an end or a corner of the item that comes
  // within reach of another item's edge snaps to it, per axis
  // (mitcad#4505).
  QPointF delta = m_pointer - m_moveFrom;
  const QPointF free = toBlock(sheet) - m_moveFromRaw;
  QVector<QPointF> anchors;
  if (m_selectedKind == Kind::Line) {
    anchors = {m_lineBefore.p1(), m_lineBefore.p2()};
  } else {
    anchors = {m_boxBefore.topLeft(), m_boxBefore.topRight(), m_boxBefore.bottomLeft(), m_boxBefore.bottomRight()};
  }
  // The nearest snap per axis: how far it is from where the pointer took
  // the anchor, and the move that puts the anchor exactly on the edge.
  std::optional<std::pair<double, double>> snapX;
  std::optional<std::pair<double, double>> snapY;
  for (const QPointF& anchor : anchors) {
    const QPointF moved = anchor + free;
    if (const std::optional<double> x = nearEdgeX(moved, m_reach)) {
      const double off = std::abs(*x - moved.x());
      if (!snapX || off < snapX->first) {
        snapX = std::make_pair(off, *x - anchor.x());
      }
    }
    if (const std::optional<double> y = nearEdgeY(moved, m_reach)) {
      const double off = std::abs(*y - moved.y());
      if (!snapY || off < snapY->first) {
        snapY = std::make_pair(off, *y - anchor.y());
      }
    }
  }
  if (snapX) {
    delta.setX(snapX->second);
  }
  if (snapY) {
    delta.setY(snapY->second);
  }
  if (m_selectedKind == Kind::Line) {
    const QLineF& before = m_lineBefore;
    const double minX = std::min(before.x1(), before.x2());
    const double maxX = std::max(before.x1(), before.x2());
    const double minY = std::min(before.y1(), before.y2());
    const double maxY = std::max(before.y1(), before.y2());
    delta.setX(bounded(delta.x(), -minX, m_width - maxX));
    delta.setY(bounded(delta.y(), -minY, m_height - maxY));
    m_lines[m_selectedIndex] = before.translated(delta);
  } else if (m_selectedKind == Kind::Field || m_selectedKind == Kind::Image) {
    const QRectF& before = m_boxBefore;
    delta.setX(bounded(delta.x(), -before.left(), m_width - before.right()));
    delta.setY(bounded(delta.y(), -before.top(), m_height - before.bottom()));
    if (m_selectedKind == Kind::Field) {
      m_fields[m_selectedIndex].cell = before.translated(delta);
    } else {
      m_images[m_selectedIndex].box = before.translated(delta);
    }
  }
  if (delta != QPointF()) {
    m_moved = true;
  }
}

QString TitleBlockEditor::release(const QPointF& sheet) {
  if (!m_moving) {
    return QString();
  }
  moveTo(sheet);
  // The move ended by moveTo (its item gone) reads nothing (mitcad#4402).
  const bool ended = !m_moving;
  const bool resized = m_handle != BlockHandle::None;
  m_moving = false;
  m_handle = BlockHandle::None;
  if (ended || !m_moved || !selectionValid()) {
    m_moved = false;
    return QString();
  }
  m_moved = false;
  m_changed = true;
  if (m_selectedKind == Kind::Line) {
    const QLineF& l = m_lines.at(m_selectedIndex);
    return QStringLiteral("line %1 %2: %3 %4")
        .arg(m_selectedIndex + 1)
        .arg(resized ? QStringLiteral("resized") : QStringLiteral("moved"), pointText(l.p1()), pointText(l.p2()));
  }
  const QRectF box =
      m_selectedKind == Kind::Field ? m_fields.at(m_selectedIndex).cell : m_images.at(m_selectedIndex).box;
  const QString what = m_selectedKind == Kind::Field ? QStringLiteral("field") : QStringLiteral("image");
  // A resize gives the box's size too (mitcad#4505).
  if (resized) {
    return QStringLiteral("%1 %2 resized: %3 %4x%5")
        .arg(what)
        .arg(m_selectedIndex + 1)
        .arg(pointText(box.topLeft()), number(box.width()), number(box.height()));
  }
  return QStringLiteral("%1 %2 moved: %3").arg(what).arg(m_selectedIndex + 1).arg(pointText(box.topLeft()));
}

bool TitleBlockEditor::escape() {
  // A move with the button still held: the item goes back where the move
  // started and the move ends; the selection stays for the next Esc
  // (mitcad#4402).
  if (m_moving) {
    cancelMove();
    return true;
  }
  if (m_first) {
    m_first.reset();
    return true;
  }
  if (m_tool != Tool::Select) {
    m_tool = Tool::Select;
    m_pendingData.clear();
    m_pendingFormat.clear();
    return true;
  }
  if (m_selectedKind != Kind::None) {
    select(Kind::None, -1);
    return true;
  }
  return false;
}

QString TitleBlockEditor::deleteSelected() {
  const int i = m_selectedIndex;
  QString what;
  switch (m_selectedKind) {
  case Kind::Line:
    m_lines.removeAt(i);
    if (i < static_cast<int>(m_lineStyles.size())) {
      m_lineStyles.removeAt(i);
    }
    what = QStringLiteral("line %1").arg(i + 1);
    break;
  case Kind::Field:
    m_fields.removeAt(i);
    what = QStringLiteral("field %1").arg(i + 1);
    break;
  case Kind::Image:
    m_images.removeAt(i);
    what = QStringLiteral("image %1").arg(i + 1);
    break;
  case Kind::None:
    return QString();
  }
  m_moving = false;
  m_moved = false;
  m_handle = BlockHandle::None;
  m_changed = true;
  select(Kind::None, -1);
  return what;
}

bool TitleBlockEditor::setFieldLabel(const QString& value) {
  if (m_selectedKind != Kind::Field || m_fields.at(m_selectedIndex).label == value) {
    return false;
  }
  m_fields[m_selectedIndex].label = value;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setFieldText(const QString& value) {
  if (m_selectedKind != Kind::Field || m_fields.at(m_selectedIndex).text == value) {
    return false;
  }
  m_fields[m_selectedIndex].text = value;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setFieldHeight(double value) {
  const double h = value > 0.0 && std::isfinite(value) ? value : 0.0;
  if (m_selectedKind != Kind::Field || m_fields.at(m_selectedIndex).height == h) {
    return false;
  }
  m_fields[m_selectedIndex].height = h;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setFieldLabelHeight(double value) {
  const double h = value > 0.0 && std::isfinite(value) ? value : 0.0;
  if (m_selectedKind != Kind::Field || !selectionValid() || m_fields.at(m_selectedIndex).labelHeight == h) {
    return false;
  }
  m_fields[m_selectedIndex].labelHeight = h;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setFieldStyle(bool label, const FieldStyle& style) {
  if (m_selectedKind != Kind::Field || !selectionValid()) {
    return false;
  }
  FieldStyle& own = label ? m_fields[m_selectedIndex].labelStyle : m_fields[m_selectedIndex].style;
  if (own == style) {
    return false;
  }
  own = style;
  m_changed = true;
  return true;
}

QJsonObject fieldStyleJson(const FieldStyle& style) {
  QJsonObject out;
  if (style.bold) {
    out.insert(QStringLiteral("bold"), true);
  }
  if (style.italic) {
    out.insert(QStringLiteral("italic"), true);
  }
  if (style.underline) {
    out.insert(QStringLiteral("underline"), true);
  }
  return out;
}

FieldStyle fieldStyleOf(const QJsonObject& json) {
  FieldStyle style;
  style.bold = json.value(QStringLiteral("bold")).toBool();
  style.italic = json.value(QStringLiteral("italic")).toBool();
  style.underline = json.value(QStringLiteral("underline")).toBool();
  return style;
}

bool TitleBlockEditor::setFieldAlign(FieldAlign align) {
  if (m_selectedKind != Kind::Field || !selectionValid() || m_fields.at(m_selectedIndex).align == align) {
    return false;
  }
  m_fields[m_selectedIndex].align = align;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setSelectedBox(const QRectF& typed) {
  if ((m_selectedKind != Kind::Field && m_selectedKind != Kind::Image) || !selectionValid() || m_moving) {
    return false;
  }
  const QRectF wanted = typed.normalized();
  if (!std::isfinite(wanted.left()) || !std::isfinite(wanted.top()) || !std::isfinite(wanted.width()) ||
      !std::isfinite(wanted.height())) {
    return false;
  }
  constexpr double kSmallest = 0.1;
  const double w = std::clamp(wanted.width(), kSmallest, m_width);
  const double h = std::clamp(wanted.height(), kSmallest, m_height);
  const QRectF box(std::clamp(wanted.left(), 0.0, m_width - w), std::clamp(wanted.top(), 0.0, m_height - h), w, h);
  QRectF& current = m_selectedKind == Kind::Field ? m_fields[m_selectedIndex].cell : m_images[m_selectedIndex].box;
  if (current == box) {
    return false;
  }
  current = box;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setSelectedLine(const QLineF& typed) {
  if (m_selectedKind != Kind::Line || !selectionValid() || m_moving) {
    return false;
  }
  const QLineF line(clampedPoint(typed.p1()), clampedPoint(typed.p2()));
  if (!std::isfinite(line.x1()) || !std::isfinite(line.y1()) || !std::isfinite(line.x2()) ||
      !std::isfinite(line.y2()) || line.p1() == line.p2() || line == m_lines.at(m_selectedIndex)) {
    return false;
  }
  m_lines[m_selectedIndex] = line;
  m_changed = true;
  return true;
}

BlockLineStyle TitleBlockEditor::shownLineStyle() const {
  if (m_selectedKind == Kind::Line && selectionValid() && m_selectedIndex < static_cast<int>(m_lineStyles.size())) {
    return m_lineStyles.at(m_selectedIndex);
  }
  return m_lineStyle;
}

bool TitleBlockEditor::setLineStyle(const BlockLineStyle& style) {
  static const QStringList widths{QStringLiteral("thin"), QStringLiteral("thick"), QStringLiteral("extra_thick")};
  static const QStringList patterns{QStringLiteral("continuous"), QStringLiteral("dashed"), QStringLiteral("chain"),
                                    QStringLiteral("phantom")};
  if (!widths.contains(style.width) || !patterns.contains(style.pattern) || !std::isfinite(style.patternScale) ||
      style.patternScale < kBlockPatternScaleMin || style.patternScale > kBlockPatternScaleMax) {
    return false;
  }
  bool changed = false;
  const bool lineSelected = m_selectedKind == Kind::Line && selectionValid() &&
                            m_selectedIndex < static_cast<int>(m_lineStyles.size());
  if (lineSelected && m_lineStyles.at(m_selectedIndex) != style) {
    m_lineStyles[m_selectedIndex] = style;
    m_changed = true;
    changed = true;
  }
  // The Line tool's too, so that its next lines are drawn alike.
  if ((m_tool == Tool::Line || !lineSelected) && m_lineStyle != style) {
    m_lineStyle = style;
    changed = true;
  }
  return changed;
}

QString blockLinePen(const BlockLineStyle& style) {
  // The model's sketch_pen (core/model-drawing/src/annotate.rs): a thin
  // dashed line is the hidden pen, the others the pattern's name with the
  // width's.
  QString pattern;
  if (style.pattern == QStringLiteral("dashed")) {
    pattern = style.width == QStringLiteral("thin") ? QStringLiteral("hidden") : QStringLiteral("dashed");
  } else if (style.pattern == QStringLiteral("chain") || style.pattern == QStringLiteral("phantom")) {
    pattern = style.pattern;
  }
  if (pattern.isEmpty()) {
    return style.width;
  }
  if (style.width == QStringLiteral("thin")) {
    return pattern;
  }
  return pattern + QLatin1Char('_') + style.width;
}

QJsonArray TitleBlockEditor::propertiesJson() const {
  QJsonArray out;
  for (const BlockProperty& p : m_properties) {
    QJsonObject property{{QStringLiteral("name"), p.name.trimmed()}};
    if (!p.value.trimmed().isEmpty()) {
      property.insert(QStringLiteral("default"), p.value.trimmed());
    }
    out.append(property);
  }
  return out;
}

int TitleBlockEditor::addProperty() {
  QString name;
  for (int n = 1;; ++n) {
    name = QStringLiteral("Property %1").arg(n);
    if (propertyNameProblem(-1, name) == PropertyNameProblem::None) {
      break;
    }
  }
  m_properties.append(BlockProperty{name, QString()});
  m_changed = true;
  return static_cast<int>(m_properties.size()) - 1;
}

PropertyNameProblem TitleBlockEditor::propertyNameProblem(int index, const QString& typed) const {
  const QString name = typed.trimmed();
  if (name.isEmpty()) {
    return PropertyNameProblem::Empty;
  }
  if (name.contains(QLatin1Char('{')) || name.contains(QLatin1Char('}'))) {
    return PropertyNameProblem::Brace;
  }
  // One the template had before the name was filled in by itself keeps it
  // (mitcad#8131).
  const bool own = index >= 0 && index < static_cast<int>(m_properties.size()) &&
                   m_properties.at(index).name.trimmed().compare(name, Qt::CaseInsensitive) == 0;
  if ((!own && titleBlockNames().contains(name, Qt::CaseInsensitive)) ||
      name.startsWith(QStringLiteral("param:"), Qt::CaseInsensitive)) {
    return PropertyNameProblem::BuiltIn;
  }
  for (int i = 0; i < static_cast<int>(m_properties.size()); ++i) {
    if (i != index && m_properties.at(i).name.trimmed().compare(name, Qt::CaseInsensitive) == 0) {
      return PropertyNameProblem::Taken;
    }
  }
  return PropertyNameProblem::None;
}

namespace {

// A field's text with its {old} names (spaces around them and their case
// aside) written {renamed}.
QString renamedKeys(const QString& text, const QString& old, const QString& renamed) {
  QString out;
  qsizetype from = 0;
  while (true) {
    const qsizetype open = text.indexOf(QLatin1Char('{'), from);
    const qsizetype close = open < 0 ? -1 : text.indexOf(QLatin1Char('}'), open + 1);
    if (open < 0 || close < 0) {
      out += text.mid(from);
      return out;
    }
    out += text.mid(from, open - from);
    const QString key = text.mid(open + 1, close - open - 1);
    if (key.trimmed().compare(old, Qt::CaseInsensitive) == 0) {
      out += QLatin1Char('{') + renamed + QLatin1Char('}');
    } else {
      out += text.mid(open, close - open + 1);
    }
    from = close + 1;
  }
}

} // namespace

bool TitleBlockEditor::renameProperty(int index, const QString& typed) {
  if (index < 0 || index >= static_cast<int>(m_properties.size())) {
    return false;
  }
  const QString name = typed.trimmed();
  const QString old = m_properties.at(index).name.trimmed();
  if (name == old || propertyNameProblem(index, name) != PropertyNameProblem::None) {
    return false;
  }
  m_properties[index].name = name;
  for (BlockField& field : m_fields) {
    field.text = renamedKeys(field.text, old, name);
  }
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setPropertyValue(int index, const QString& value) {
  if (index < 0 || index >= static_cast<int>(m_properties.size()) || m_properties.at(index).value == value) {
    return false;
  }
  m_properties[index].value = value;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::removeProperty(int index) {
  if (index < 0 || index >= static_cast<int>(m_properties.size())) {
    return false;
  }
  m_properties.removeAt(index);
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setShowFrame(bool shown) {
  if (shown == m_showFrame) {
    return false;
  }
  m_showFrame = shown;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setShowTitleBlock(bool shown) {
  if (shown == m_showTitleBlock) {
    return false;
  }
  m_showTitleBlock = shown;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setZones(bool shown) {
  if (!m_showFrame || shown == m_zones) {
    return false;
  }
  m_zones = shown;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setRevisionTable(bool shown) {
  if (shown == m_revisionTable) {
    return false;
  }
  m_revisionTable = shown;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setRevisionRows(int rows) {
  const int bounded = std::clamp(rows, 1, 50);
  if (bounded == m_revisionRows) {
    return false;
  }
  m_revisionRows = bounded;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setRevisionPlace(const QString& place) {
  if (place == m_revisionPlace ||
      (place != QStringLiteral("above_block") && place != QStringLiteral("frame_top_right"))) {
    return false;
  }
  m_revisionPlace = place;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setRevisionHeading(int column, const QString& heading) {
  if (column < 0 || column >= static_cast<int>(m_revisionColumns.size()) ||
      m_revisionColumns.at(column).heading == heading) {
    return false;
  }
  m_revisionColumns[column].heading = heading;
  m_revisionColumnsOwn = true;
  m_changed = true;
  return true;
}

bool TitleBlockEditor::setRevisionWidth(int column, double width) {
  if (column < 0 || column >= static_cast<int>(m_revisionColumns.size()) || !std::isfinite(width)) {
    return false;
  }
  // The description's 0 takes the rest; any other column is at least 1 mm.
  const double kept = (column == 1 && width <= 0.0) ? 0.0 : std::clamp(width, 1.0, 2000.0);
  if (kept == m_revisionColumns.at(column).width) {
    return false;
  }
  m_revisionColumns[column].width = kept;
  m_revisionColumnsOwn = true;
  m_changed = true;
  return true;
}

QJsonValue TitleBlockEditor::revisionTableJson() const {
  if (!m_revisionTable) {
    return QJsonValue(QJsonValue::Null);
  }
  QJsonObject out = m_revisionLayout;
  out.insert(QStringLiteral("rows"), m_revisionRows);
  if (m_revisionPlace == QStringLiteral("above_block")) {
    out.remove(QStringLiteral("place"));
  } else {
    out.insert(QStringLiteral("place"), m_revisionPlace);
  }
  if (m_revisionColumnsOwn) {
    QJsonArray columns;
    for (const RevisionTableColumn& c : m_revisionColumns) {
      QJsonObject column{{QStringLiteral("heading"), c.heading}};
      if (c.width > 0.0) {
        column.insert(QStringLiteral("width"), c.width);
      }
      columns.append(column);
    }
    out.insert(QStringLiteral("columns"), columns);
  } else {
    out.remove(QStringLiteral("columns"));
  }
  return out;
}

QVector<RevisionTableColumn> defaultRevisionColumns() {
  return {{QStringLiteral("REV"), 12.0},
          {QStringLiteral("DESCRIPTION"), 0.0},
          {QStringLiteral("DATE"), 24.0},
          {QStringLiteral("BY"), 28.0}};
}

QString TitleBlockEditor::summary() const {
  const auto count = [](qsizetype n, const char* one, const char* many) {
    return QStringLiteral("%1 %2").arg(n).arg(QString::fromLatin1(n == 1 ? one : many));
  };
  return QStringLiteral("%1, %2, %3")
      .arg(count(m_lines.size(), "line", "lines"), count(m_fields.size(), "field", "fields"),
           count(m_images.size(), "image", "images"));
}

QString titleBlockHandleName(BlockHandle handle) {
  switch (handle) {
  case BlockHandle::LineStart:
    return QStringLiteral("line start");
  case BlockHandle::LineEnd:
    return QStringLiteral("line end");
  case BlockHandle::Left:
    return QStringLiteral("left");
  case BlockHandle::Right:
    return QStringLiteral("right");
  case BlockHandle::Bottom:
    return QStringLiteral("bottom");
  case BlockHandle::Top:
    return QStringLiteral("top");
  case BlockHandle::BottomLeft:
    return QStringLiteral("bottom left");
  case BlockHandle::BottomRight:
    return QStringLiteral("bottom right");
  case BlockHandle::TopLeft:
    return QStringLiteral("top left");
  case BlockHandle::TopRight:
    return QStringLiteral("top right");
  case BlockHandle::None:
    break;
  }
  return QStringLiteral("none");
}

QString fieldAlignName(FieldAlign align) {
  switch (align) {
  case FieldAlign::Center:
    return QStringLiteral("center");
  case FieldAlign::Right:
    return QStringLiteral("right");
  case FieldAlign::Left:
    break;
  }
  return QStringLiteral("left");
}

FieldAlign fieldAlignOf(const QString& name) {
  if (name == QStringLiteral("center")) {
    return FieldAlign::Center;
  }
  if (name == QStringLiteral("right")) {
    return FieldAlign::Right;
  }
  return FieldAlign::Left;
}

const QStringList& titleBlockNames() {
  static const QStringList names{
      QStringLiteral("title"),       QStringLiteral("name"),
      QStringLiteral("drawing"),     QStringLiteral("number"),
      QStringLiteral("part_number"), QStringLiteral("part_name"),
      QStringLiteral("sheet_part_number"), QStringLiteral("description"),
      QStringLiteral("author"),      QStringLiteral("date"),
      QStringLiteral("scale"),       QStringLiteral("sheet"),
      QStringLiteral("sheet_number"), QStringLiteral("sheets"),
      QStringLiteral("size"),        QStringLiteral("units"),
      QStringLiteral("projection"),  QStringLiteral("revision"),
      QStringLiteral("release"),     QStringLiteral("material"),
      QStringLiteral("mass")};
  return names;
}

QString titleBlockToolName(TitleBlockEditor::Tool tool) {
  switch (tool) {
  case TitleBlockEditor::Tool::Line:
    return QStringLiteral("line");
  case TitleBlockEditor::Tool::Field:
    return QStringLiteral("field");
  case TitleBlockEditor::Tool::Image:
    return QStringLiteral("image");
  case TitleBlockEditor::Tool::Select:
    break;
  }
  return QStringLiteral("select");
}

QString titleBlockImageFormat(const QByteArray& bytes) {
  if (bytes.startsWith(QByteArray("\x89PNG\r\n\x1a\n", 8))) {
    return QStringLiteral("png");
  }
  if (bytes.startsWith(QByteArray("\xff\xd8\xff", 3))) {
    return QStringLiteral("jpeg");
  }
  const QByteArray head = bytes.left(4096);
  const qsizetype at = head.indexOf("<svg");
  if (at >= 0 && at + 4 < head.size()) {
    const char next = head.at(at + 4);
    if (next == ' ' || next == '\t' || next == '\n' || next == '\r' || next == '>' || next == '/') {
      return QStringLiteral("svg");
    }
  }
  return QString();
}

} // namespace mitcad::drawings
