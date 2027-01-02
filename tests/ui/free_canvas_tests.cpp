#include "test_helpers.h"
#include <QImage>

namespace {
void middle(Canvas &canvas, QEvent::Type type, QPointF at) {
    const auto button = type == QEvent::MouseMove ? Qt::NoButton : Qt::MiddleButton;
    const auto buttons = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::MiddleButton;
    QMouseEvent event(type, at, canvas.mapToGlobal(at), button, buttons, Qt::NoModifier);
    QApplication::sendEvent(&canvas, &event);
}
}

void checkFreeCanvas() {
    Canvas canvas(nullptr);
    canvas.setAttribute(Qt::WA_DontShowOnScreen);
    canvas.resize(940, 680);
    canvas.show();
    Session engine;
    const auto scene = request(engine, {{"op", "new"}, {"source", "A=(-1,0)\nB=(1,0)\nl=line(A,B)"}});
    check(scene["ok"].toBool() && canvas.display(scene), "Could not display free canvas");
    const auto lineY = qRound(canvas.toWidget({450, 320}).y());
    qint64 lineId = 0;
    for (const auto part : scene["upsert"].toArray())
        if (part.toObject()["kind"] == "line") {
            lineId = part.toObject()["id"].toInteger();
            check(part.toObject()["infinite"].toBool(), "Line has no infinite geometry metadata");
        }
    check(lineId != 0, "Line not found");
    qint64 picked = 0;
    QObject::connect(&canvas, &Canvas::selected, &canvas, [&](qint64 id) { picked = id; });
    const QPointF margin(5, lineY);
    mouse(&canvas, QEvent::MouseButtonPress, margin);
    mouse(&canvas, QEvent::MouseButtonRelease, margin);
    check(picked == lineId, "Infinite line cannot be selected outside the original paper");
    const auto full = canvas.grab().toImage();
    canvas.setPaperPreview(true);
    mouse(&canvas, QEvent::MouseButtonPress, margin);
    mouse(&canvas, QEvent::MouseButtonRelease, margin);
    check(picked == 0 && canvas.grab().toImage() != full, "Paper preview does not exclude off-page geometry");
    canvas.setPaperPreview(false);

    const auto before = canvas.toWidget({450, 320});
    middle(canvas, QEvent::MouseButtonPress, {100, 100});
    middle(canvas, QEvent::MouseMove, {1900, 100});
    middle(canvas, QEvent::MouseButtonRelease, {1900, 100});
    check(QLineF(before + QPointF(1800, 0), canvas.toWidget({450, 320})).length() < .01,
          "Canvas pan still stops at the paper boundary");
    QJsonArray nodes;
    QObject::connect(&canvas, &Canvas::drawingCreated, &canvas, [&](const QString &, const QJsonArray &n, const QJsonArray &) { nodes = n; });
    canvas.setTool(Canvas::Tool::Point);
    mouse(&canvas, QEvent::MouseButtonPress, {400, 400});
    mouse(&canvas, QEvent::MouseButtonRelease, {400, 400});
    check(!nodes.isEmpty(), "Cannot construct a point in the extended workspace");
    const auto append = request(engine, {{"op", "draw"}, {"mode","point"},{"points",nodes}});
    check(append["ok"].toBool() && canvas.display(append), "Engine rejected an off-page construction");
    const auto p = points(append).value("C");
    check(p["px"].toDouble() < 0 && canvas.contentBounds().left() < 0, "Point or finite bounds stayed confined to paper");
    const auto outside = canvas.toWidget({p["px"].toDouble(), p["py"].toDouble()});
    check(QLineF(outside, QPointF(400, 400)).length() < .01, "World coordinates jumped during off-page creation");
    const auto savedCamera = canvas.toWidget({450,320});
    canvas.setPaperPreview(true);
    canvas.setPaperPreview(false);
    check(canvas.toWidget({450,320}) == savedCamera, "Paper preview lost the free camera");
    canvas.fitView();
    check(canvas.visibleBounds().contains(canvas.contentBounds()), "Fit view does not include the extended drawing");

    const auto independent = request(engine, {{"op","new"}, {"source","A=(0,0)\nB=(1,0)"}});
    check(canvas.display(independent), "Could not start independent drawing");
    canvas.resetDocumentView();
    const auto aBefore = location(canvas, points(independent)["A"]);
    const auto refit = request(engine, {{"op","apply"}, {"source","A=(0,0)\nB=(1,0)\nC=(8,2)"}});
    check(canvas.display(refit), "Could not apply expanded source");
    const auto aAfter = location(canvas, points(refit)["A"]);
    check(QLineF(aBefore, aAfter).length() <= 1.5, "Reference frame refit moved the free camera");
}
