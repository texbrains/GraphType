#pragma once

#include "canvas/label_paths.h"
#include "canvas/paper_chrome.h"

#include <QCoreApplication>
#include <QHideEvent>
#include <QLabel>
#include <QLineEdit>
#include <QShowEvent>
#include <QTimer>
#include <algorithm>
#include <cmath>
#include <functional>

// Paint the same layout paths as the canvas, directly onto the current widget
// device. Only the timer is local; parsing/typesetting stays in the engine.
class MathPreview final : public QLabel {
public:
    explicit MathPreview(QWidget *parent = nullptr) : QLabel(parent) {
        setAlignment(Qt::AlignCenter);
        setTextFormat(Qt::PlainText);
        setWordWrap(true);
        setMinimumHeight(86);
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
        timer.setSingleShot(true);
        timer.setInterval(240);
        connect(&timer, &QTimer::timeout, this, [this] {
            if (isVisible() && build && request) request(build(), this);
        });
    }

    using Build = std::function<QJsonObject()>;
    using Request = std::function<void(const QJsonObject &, QLabel *)>;

    void observe(const QList<QLineEdit *> &fields, Build next, Request send) {
        build = std::move(next);
        request = std::move(send);
        for (auto *field : fields)
            connect(field, &QLineEdit::textChanged, this, &MathPreview::schedule);
        if (isVisible()) schedule();
    }

    void schedule() {
        invalidate();
        if (!isVisible() || !isEnabled() || !build || !request) return;
        setText(QCoreApplication::translate("Studio", "Rendering expression…"));
        setAccessibleName(text());
        loading = true;
        timer.start();
    }

    void cancel() { invalidate(); }

    quint64 token() const { return generation; }
    bool current(quint64 token) const { return isVisible() && token == generation; }
    bool awaiting(quint64 token) const { return current(token) && loading; }
    qsizetype pathCount() const { return qsizetype(paths.size()); }

    void fail(const QString &message) {
        loading = false;
        paths.clear();
        bounds = {};
        setToolTip({});
        setText(message);
        setAccessibleName(message);
        update();
    }

    bool showPreview(const QJsonObject &reply) {
        const auto box = reply["bounds"].toArray();
        const auto latex = reply["latex"].toString();
        const auto body = reply["body"].toObject();
        const auto pathsValue = body["paths"];
        LabelPaths next;
        if (box.size() != 4 || latex.isEmpty() || !pathsValue.isArray()
            || !std::all_of(box.begin(), box.end(), [](const QJsonValue &v) {
                return v.isDouble() && std::isfinite(v.toDouble());
            })
            || !readLabelPaths(pathsValue.toArray(), next))
            return false;
        const QRectF nextBounds(QPointF(box[0].toDouble(), box[1].toDouble()),
                               QPointF(box[2].toDouble(), box[3].toDouble()));
        if (!nextBounds.isValid() || !std::isfinite(nextBounds.width())
            || !std::isfinite(nextBounds.height()))
            return false;
        loading = false;
        paths = std::move(next);
        bounds = nextBounds;
        clear();
        setToolTip(latex);
        setAccessibleName(latex);
        update();
        return true;
    }

protected:
    void showEvent(QShowEvent *event) override {
        QLabel::showEvent(event);
        schedule();
    }
    void hideEvent(QHideEvent *event) override {
        invalidate();
        QLabel::hideEvent(event);
    }
    void paintEvent(QPaintEvent *event) override {
        if (paths.empty()) {
            QLabel::paintEvent(event);
            return;
        }
        QPainter painter(this);
        painter.fillRect(contentsRect(), PaperChrome::paper); // preview the actual paper ink, independent of UI theme
        const QRectF area = QRectF(contentsRect()).adjusted(8, 6, -8, -6);
        const double zoom = std::min({area.width() / bounds.width(),
                                     area.height() / bounds.height(), 1.5});
        if (!std::isfinite(zoom) || zoom <= 0.) return;
        drawLabelPaths(painter, paths, area.center() - bounds.center() * zoom, zoom);
    }

private:
    void invalidate() {
        ++generation;
        timer.stop();
        loading = false;
        paths.clear();
        bounds = {};
        clear();
        setToolTip({});
        setAccessibleName({});
        update();
    }

    Build build;
    Request request;
    QTimer timer;
    quint64 generation = 0;
    bool loading = false;
    LabelPaths paths;
    QRectF bounds;
};
