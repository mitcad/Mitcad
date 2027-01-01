// SPDX-License-Identifier: MIT
#pragma once

// How a page of the Preferences dialog fits a width narrower than its rows
// (mitcad#8166, GitHub #2163): a row of settings side by side puts its later
// settings on the next line, a grid of check boxes takes fewer columns, a
// field goes under its label (QFormLayout::WrapLongRows, as in the command
// panels), and nothing scrolls sideways. At a width where a row fits as it
// is, it is laid out as before.

#include <QGridLayout>
#include <QHBoxLayout>
#include <QRect>
#include <QSize>
#include <QStringList>

class QLayoutItem;
class QScrollArea;
class QWidget;

namespace mitcad {

// The least room between two settings on one line
// (docs/ui-conventions.md, "Where a new preference goes", rule 4).
constexpr int kPreferencesSettingGap = 12;

// A row of settings: the box it is on one line while its settings fit there,
// else lines of whole settings, each at its natural width. A setting starts
// after a gap or a stretch, at a label that names a control, and at a check
// box or a radio button; the parts of one setting stay together. The least
// width is the widest setting's.
class SettingRowLayout : public QHBoxLayout {
public:
  SettingRowLayout() = default;
  explicit SettingRowLayout(QWidget* parent) : QHBoxLayout(parent) {}

  // How many settings `row` has.
  static int settingCount(const QHBoxLayout& row);

  QSize minimumSize() const override;
  bool hasHeightForWidth() const override;
  int heightForWidth(int width) const override;
  int minimumHeightForWidth(int width) const override;
  void setGeometry(const QRect& rect) override;

private:
  bool onOneLine(int width) const;
  // The settings on their lines in `rect`, placed when `apply`; the height
  // they take.
  int arrange(const QRect& rect, bool apply) const;
};

// A grid of settings that takes fewer columns where its own do not fit, once
// it may (reflowPreferencesPage): the settings then go on in reading order.
class SettingGridLayout : public QGridLayout {
public:
  using QGridLayout::QGridLayout;
  void setReflows(bool reflows);

  QSize minimumSize() const override;
  bool hasHeightForWidth() const override;
  int heightForWidth(int width) const override;
  int minimumHeightForWidth(int width) const override;
  void setGeometry(const QRect& rect) override;

private:
  bool asMade(int width) const;
  int arrange(const QRect& rect, bool apply) const;
  bool m_reflows = false;
};

// Lets a page of the Preferences dialog, whose rows are made, take a width
// narrower than they are side by side: its forms, its rows and grids of
// settings, and its line edits and sliders, which shrink to a width that can
// still be read and used.
void reflowPreferencesPage(QWidget* page);

// The controls and texts of the page shown in `area` that its width or its
// height cuts, by their object names or texts: a control beyond the page's
// edges, or narrower than it needs. Empty: every row can be scrolled into
// view whole.
QStringList preferencesCutRows(const QScrollArea& area);

} // namespace mitcad
