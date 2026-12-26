// SPDX-License-Identifier: MIT
#pragma once

#include <QScrollArea>
#include <QString>

class QResizeEvent;
class QVBoxLayout;
class QWidget;

namespace mitcad {

// The page a parameter form scrolls in (Edit Parameters' Form tab): its
// vertical scroll bar shows only while the form is higher than the view
// (mitcad#6527). The bar's room is kept beside the form while it is hidden,
// so that a field shown or hidden that makes the page scroll or not changes
// no control's width (docs/ui-reference/forms.md, "Width"). The page takes
// the form over.
class FormPage : public QScrollArea {
public:
  explicit FormPage(QWidget* form, QWidget* parent = nullptr);

  // The height the form and its margins need at the view's width.
  int neededHeight() const;
  // The bar's state for the log: "hidden: needs 240 px of 500 px" or
  // "shown: needs 800 px of 500 px" (neededHeight() of the view's height).
  QString scrollBarText() const;

protected:
  void resizeEvent(QResizeEvent* event) override;

private:
  // The margin at the form's right: with the bar's room while it is hidden.
  void keepBarRoom();

  QVBoxLayout* m_layout = nullptr;
};

} // namespace mitcad
