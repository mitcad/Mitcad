// SPDX-License-Identifier: MIT
#pragma once

// The Image Adjust dialog of 2D drafting (mitcad#5453, app/COMMANDS.md "2D
// drafting: the Quick Select and Image Adjust dialogs"): the command line's
// Image Adjust (`imageadjust`) and PDF Adjust (`pdfadjust`) as a dialog.
// For images Brightness, Contrast and Fade, each a slider with a number
// field (0 to 100); for PDF underlays Fade (0 to 80), Contrast (20 to 100)
// and Monochrome, the ranges the model takes. Each change is told at once
// (`changed`), so that the view shows it while a slider is dragged; Reset
// sets the values a new image or underlay has; OK keeps them and Cancel
// asks for what was there before (the caller takes the changes back).
//
// Logs (for the UI tests): "Image Adjust dialog opened: brightness 50,
// contrast 50, fade 0" (a PDF underlay's "contrast 100, fade 0, monochrome
// no") and "Image Adjust dialog values: …" at each change.

#include <QDialog>
#include <QJsonObject>
#include <QString>

class QCheckBox;
class QFormLayout;
class QSlider;
class QSpinBox;

namespace mitcad::drawings {

class DraftImageAdjustDialog : public QDialog {
  Q_OBJECT
public:
  enum class Kind { Image, Pdf };

  // `start`: the first selected image's or underlay's values
  // (`brightness`, `contrast`, `fade`, `monochrome`, as the
  // `drafting_images` query gives them); what it lacks, the defaults.
  DraftImageAdjustDialog(Kind kind, const QJsonObject& start, QWidget* parent = nullptr);

  Kind kind() const { return m_kind; }
  // The values now, as `drafting_adjust_image` takes them: an image's
  // `brightness`, `contrast` and `fade`; an underlay's `fade`, `contrast`
  // and `monochrome`.
  QJsonObject values() const;
  // The values a new image or underlay has (Reset).
  static QJsonObject defaults(Kind kind);
  // Sets the values (those it holds), telling the change once.
  void setValues(const QJsonObject& values);

  // The controls, for the tests.
  QSpinBox* number(const QString& key) const;
  QSlider* slider(const QString& key) const;
  QCheckBox* monochromeCheck() const { return m_monochrome; }

signals:
  // The values changed: the caller previews them.
  void changed(const QJsonObject& values);

private:
  // A slider with its number field, kept together, under `label`.
  void addValue(QFormLayout* form, const QString& key, const QString& label, const QString& tip, int low, int high,
                int value);
  void tell();

  Kind m_kind;
  QCheckBox* m_monochrome = nullptr;
  // While values are set together: one change told.
  bool m_setting = false;
  QString m_logged;
};

} // namespace mitcad::drawings
