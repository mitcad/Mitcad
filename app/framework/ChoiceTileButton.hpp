// SPDX-License-Identifier: MIT
#pragma once

#include <QImage>
#include <QSize>
#include <QString>
#include <QToolButton>

#include <functional>

class QEvent;
class QFocusEvent;
class QKeyEvent;
class QLabel;
class QResizeEvent;

namespace mitcad {

// A choice shown as a tile in a command panel (InputDef::choiceTile,
// mitcad#427): the chosen option's picture, its name and a smaller line
// under it. A click, or Enter or Space while it has the keyboard, calls
// `activated`. It takes the keyboard by Tab only: after a click Enter still
// confirms the command.
//
// Its picture is `imageSize` px square (mitcad#3104, GitHub
// mitcad/Mitcad#1093): 40 for a component's picture (BUILD's tiles), a
// line high (24) for a material's or an appearance's swatch, whose name
// must stay readable beside it. The name and the line under it wrap at
// their words and are never elided: the tile's height follows its width
// (heightForWidth, and its size hints say the height at its width now, for
// a container that lays out by the hints), and its least width holds the
// longest word of either beside the picture, so that a form that wraps
// long rows puts the tile under its label rather than cutting a word. The
// line under the name follows the tile's font as it changes (a larger
// Text size).
class ChoiceTileButton : public QToolButton {
public:
  static constexpr int kDefaultImageSize = 40;
  // A material's or an appearance's swatch: a line high.
  static constexpr int kSwatchImageSize = 24;

  explicit ChoiceTileButton(std::function<void()> activated, int imageSize = kDefaultImageSize,
                            QWidget* parent = nullptr);

  // Shows a tile (a null image: none); false when it shows that already.
  bool setTile(const QImage& image, const QString& title, const QString& detail);

  int imageSize() const { return m_imageSize; }
  QLabel* imageLabel() const { return m_image; }
  QLabel* titleLabel() const { return m_title; }
  QLabel* detailLabel() const { return m_detail; }

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override;

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  // Enter opens it, so only the user's Tab gives it the keyboard
  // (KeyboardStop.hpp, mitcad#7863).
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  // The room round the texts: the tile's margins, and the picture with its
  // gap while one is shown.
  int besideTexts() const;
  // The width of the longest word of a label's text in its font.
  static int longestWord(const QLabel* label);
  // The line under the name: 0.85 of the tile's font.
  void followFont();
  // The height the hints say: at the width it has once laid out, else at
  // its least width.
  int shownHeight() const;

  std::function<void()> m_activated;
  int m_imageSize = kDefaultImageSize;
  QLabel* m_image = nullptr;
  QLabel* m_title = nullptr;
  QLabel* m_detail = nullptr;
  qint64 m_imageKey = 0;
  bool m_shown = false;
  int m_hintHeight = -1;
};

} // namespace mitcad
