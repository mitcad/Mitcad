// SPDX-License-Identifier: MIT
// What a text looks up in the catalogues (mitcad#6973): while it lives, every
// lookup is noted, so that a test can hold a text to be one whole sentence
// and not joined from translated pieces.
#pragma once

#include <QCoreApplication>
#include <QString>
#include <QStringList>
#include <QTranslator>

class AskedTexts : public QTranslator {
public:
  AskedTexts() {
    QCoreApplication::installTranslator(this);
    // Qt answers the change of language with lookups of its own (the layout's
    // direction): no text of the test's.
    m_asked.clear();
  }
  ~AskedTexts() override { QCoreApplication::removeTranslator(this); }
  AskedTexts(const AskedTexts&) = delete;
  AskedTexts& operator=(const AskedTexts&) = delete;

  bool isEmpty() const override { return false; }

  // Notes the lookup and leaves the text as it is written.
  QString translate(const char* /*context*/, const char* source, const char* /*disambiguation*/,
                    int n) const override {
    const QString text = QString::fromUtf8(source);
    // A value's unit is no sentence.
    static const QStringList units = {QStringLiteral("%1 s"), QStringLiteral("%1 min"),
                                      QStringLiteral("%1 h %2 min"), QStringLiteral("MB"), QStringLiteral("GB")};
    if (!units.contains(text)) {
      // Joined, not with arg(): the sentence has places of its own.
      m_asked << (n < 0 ? text : QString(text + QStringLiteral(" [") + QString::number(n) + QLatin1Char(']')));
    }
    return QString();
  }

  // The sentences looked up since the last call, one with plural forms with
  // its count after it: "%n step(s) [5]".
  QStringList take() {
    const QStringList asked = m_asked;
    m_asked.clear();
    return asked;
  }

private:
  mutable QStringList m_asked;
};
