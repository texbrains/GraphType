#pragma once

#include "label_paths.h"

#include "snapping.h"
#include "profile.h"
#include <QJsonObject>
#include <QJsonArray>
#include <QSet>
#include <QList>
#include <QLineF>
#include <QPainterPath>
#include <QPen>
#include <QPixmap>
#include <QPolygonF>
#include <QWidget>
#include <QTimer>

#include <functional>
#include <memory>
#include <unordered_map>
#include <vector>

class QPrinter;

class Canvas final : public QWidget {
    Q_OBJECT
public:
    enum class Tool {
        Select, Point, Segment, Midpoint, Circle, Arrow, Formula, Text,
        Line, Intersect, Foot, Parallel, Perpendicular, Bisector, LineBisector, Tangent,
        Angle, RightAngle, Ticks, ParallelMark, Polyline, Polygon, QuadraticBezier, CubicBezier,
        Triangle, PerpendicularBisector, Incircle, Circumcircle, Measure, Distance
    };
    explicit Canvas(QWidget *parent);
    void setTool(Tool next);
    bool seedReference(qint64 id);
    void setSelection(qint64 id, const QList<qint64> &inputs);
    void setSelectionSet(const QList<qint64> &ids, qint64 primary, const QList<qint64> &inputs);
    QList<qint64> visibleObjectIds() const;
    QPointF worldDelta(QPointF pixels) const;
    void revealObjects(const QList<qint64> &ids);
    struct SnapSettings {
        bool gridVisible = false;
        bool enabled = false;
        bool toGrid = true;
        bool toGeometry = true;
        bool guides = true;
        double spacing = 0.; // zero is adaptive 1/2/5 grid
    };
    void setSnapSettings(SnapSettings settings);
    SnapSettings snapSettings() const { return snapConfig; }
    double gridWorldSpacing() const;
    void setTranslationValidator(std::function<bool(const QList<qint64> &)> validator) {
        translationValidator = std::move(validator);
    }
    void setMotionResolver(std::function<QSet<qint64>(const QList<qint64>&)> resolver);

    void setHover(qint64 id);
    QString instruction() const;
    QPointF toWidget(QPointF px) const;
    bool display(const QJsonObject &scene);
    bool canLabel(qint64 id) const;
    bool printPage(QPrinter &printer) const;
    bool printPage(QPrinter &printer, const QRectF &region, double width = 0.) const;
    QRectF contentBounds() const { return contentRegion; }
    double worldScale() const { return scale; }
    QRectF visibleBounds() const;
    void fitView();
    void setPaperPreview(bool enabled);
    void resetView();
    void resetDocumentView();
    void cancelDrag();
    void drawingResult(bool ok, const QString &reason = {});
    void drawingPreviewResult(quint64 token,const QJsonObject &reply);
    void zoomBy(double factor);

signals:
    void toolChanged();
    void drawingCreated(const QString &mode, const QJsonArray &points, const QJsonArray &arities, int branch);
    void drawingPreviewRequested(quint64 token,const QJsonObject &command);
    void drawingPreviewCancelled();
    void selected(qint64 id);
    void selectionSetRequested(const QList<qint64> &ids, qint64 primary);
    void groupMoved(const QList<qint64> &ids, double dx, double dy, bool preview);
    void batchLabelsMoved(const QJsonArray &edits, bool preview);
    void hoverChanged(qint64 id);
    void contextRequested(qint64 id, QPoint globalPosition);
    void moved(const QString &name, double x, double y, bool preview);
    void labelMoved(const QString &name, double dx, double dy, bool preview);
    void dragCancelled();
    void annotationRequested(const QJsonObject &node, bool formula);
    void zoomChanged(double zoom);

private:
    bool event(QEvent *) override;
    void paintEvent(QPaintEvent *) override;
    void wheelEvent(QWheelEvent *) override;
    void keyPressEvent(QKeyEvent *) override;
    void keyReleaseEvent(QKeyEvent *) override;
    void mousePressEvent(QMouseEvent *) override;
    void mouseMoveEvent(QMouseEvent *) override;
    void mouseReleaseEvent(QMouseEvent *) override;
    void mouseDoubleClickEvent(QMouseEvent *) override;
    void leaveEvent(QEvent *) override;
    void contextMenuEvent(QContextMenuEvent *) override;

    QRectF sheet() const;
    void zoomAt(QPointF position, double factor);
    void sendMove(QPointF position, bool preview, Qt::KeyboardModifiers modifiers);
    QPointF worldToWidget(QPointF world) const;
    QPointF widgetToWorld(QPointF widget) const;
    Snap::Targets snapTargets(const QSet<qint64> &exclude) const;
    QPointF snapPosition(QPointF raw, Qt::KeyboardModifiers modifiers, bool duringDrag);
    void startSnapDrag(const QList<qint64> &ids, QPointF anchor);
    void clearSnap();
    QRegion snapOverlayBounds() const;
    void paintSnapOverlay(QPainter &painter) const;
    void paintGrid(QPainter &painter) const;
    void finishMarquee();
    // One transient input plan for all DU-1A tools. No native ID is
    // allocated until the Rust draw operation commits.
    enum class DrawingRole { Point, Edge, Line, Circle, Triangle, Angle, Other };
    struct DrawingNode {
        qint64 id = 0;
        int draftIndex = -1;
        QPointF world;
        QString name;
        DrawingRole role=DrawingRole::Point;
        int side=-1;
        QPointF sideA{},sideB{};
        bool sameIdentity(const DrawingNode &other) const {
            return id == other.id && draftIndex == other.draftIndex && side==other.side;
        }
    };
    struct DrawingPress {
        DrawingNode node;
        QPointF pixel;
        bool dragged = false;
    };
    struct DrawingDraft {
        QList<DrawingNode> nodes;
        QList<int> arities;
        int nextArity = 1;
        QList<DrawingNode> candidates;
        int candidate = 0;
        bool pinned = false;
        QPointF pinnedAt, raw;
        Qt::KeyboardModifiers mods;
        std::optional<DrawingPress> press;
        bool awaiting = false;
        bool skipRelease = false;
        QString error;
        QJsonObject previewRequest,ghost;
        QString previewIssue;
    } drawing;
    quint64 drawingPreviewToken=0;
    QTimer drawingPreviewTimer;
    static bool pathTool(Tool mode);
    static bool twoPointTool(Tool mode);
    static bool directTool(Tool mode);
    static bool geometricTool(Tool mode);
    bool drawingRoleAllowed(DrawingRole role) const;
    bool drawingComplete(const QList<DrawingNode> &nodes) const;
    QString drawingMode() const;
    int drawingBranch() const;
    QJsonObject drawingCommand(const QList<DrawingNode> &nodes) const;
    void scheduleDrawingPreview();
    void invalidateDrawingPreview();
    void paintConstructionPreview(QPainter &painter) const;
    int pathPending() const;
    const DrawingNode *drawingHover() const;
    void updateDrawingCandidate(QPointF position, Qt::KeyboardModifiers modifiers);
    void beginDrawing(QPointF position, Qt::KeyboardModifiers modifiers);
    void releaseDrawing(QPointF position, Qt::KeyboardModifiers modifiers);
    void pickDrawingNode(DrawingNode node);
    void finishDrawing();
    void clearDrawing();
    void clearDrawingHover();
    void cycleDrawingCandidate(bool backward);
    QRegion drawingBounds() const;
    void drawDrawingDraft(QPainter &painter) const;
    QRectF marqueeRect() const;


    struct Ink {
        QPen pen;
        QBrush fill;
        QPolygonF vertices;
        QPainterPath geometryPath;
        bool region=false;
        QList<QLineF> controlGuides;
        QList<QPolygonF> strokes;
        QPolygonF tail;
        bool openHead = false;
        double radius = 0;
        LabelPaths paths;
        QPixmap label;
        double labelZoom = 0;

        bool readGeometry(const QJsonObject &body, int layer);
        bool readLabel(const QJsonArray &paths);
        void drawLabel(QPainter &painter, QPointF origin, double zoom) const;
        void draw(QPainter &painter, bool infinite = false, const QRectF &clip = {}) const;
        QLineF lineIn(const QRectF &clip) const;
        double outlineDistance(QPointF p, bool infinite = false) const;
    };

    enum class Highlight { Off, Selected, Input };

    struct Fragment {
        qint64 key = 0;
        qint64 id = 0;
        int layer = 0;
        qint64 order = 0;
        bool locked = false;
        bool infinite = false;
        QString name;
        QString kind;
        double opacity = 1;
        double fillOpacity = 1;
        double strokeOpacity = 1;
        QRectF bounds;
        QPointF offset;
        QJsonObject point;
        QString labelName;
        QPointF labelAnchor;
        std::unique_ptr<Ink> ink;

        bool visibleInk() const {
            return opacity > 0. && (layer == 3 || strokeOpacity > 0.
                       || (fillOpacity > 0. && ink && ink->fill.style() != Qt::NoBrush));
        }
        bool read(const QJsonObject &item);
        void drawStyled(QPainter &painter, const QRectF &clip) const;
        bool draggable() const { return !locked && ((layer == 3 && kind != "axis" && kind != "coords") || point["free"].toBool()); }
        void paint(QPainter &painter, const QRectF &paper, const QRectF &clip, Highlight highlight, bool hovered);
    };

    bool inMarquee(const Fragment &part, const QRectF &box, bool crossing) const;
    QRect inkRect(const QRectF &paper, const Fragment &part, bool highlighted) const;
    QRectF drawingClip() const;
    bool hasPicked(qint64 id) const;
    bool accepts(const Fragment &part, Tool mode) const;
    const Fragment *hit(QPointF position, Tool mode, bool nonPoint=false) const;
    static DrawingRole drawingRole(const Fragment &part);
    Highlight highlight(const Fragment &part) const;
    QRegion selectionBounds() const;
    QList<const Fragment *> handles() const;
    QRectF handleRect(const Fragment &handle) const;
    QRegion handleBounds() const;

    SnapSettings snapConfig;
    std::function<QSet<qint64>(const QList<qint64>&)> motionResolver;
    std::function<bool(const QList<qint64>&)> translationValidator;
    QSet<qint64> snapExcluded;
    Snap::Targets dragSnapTargets;
    QPointF dragSnapAnchor;
    std::optional<Snap::Result> activeSnap;
    QBrush desk;
    qint64 serial = -1;
    Profile::Key paintTrace;
    std::unordered_map<qint64, Fragment> fragments;
    std::unordered_map<qint64, Fragment> hiddenPoints;
    std::vector<Fragment *> paintOrder;
    Tool tool = Tool::Select;
    qint64 selectedId = 0;
    QList<qint64> selection;
    QSet<qint64> selectionIds;
    qint64 hoverId = 0;
    QList<qint64> inputIds;
    QPointF center;
    double scale = 0;
    QRectF contentRegion{0, 0, 900, 640};
    bool paperPreview = false;
    double viewZoom = 1;
    QPointF viewShift;
    double freeViewZoom = 1;
    QPointF freeViewShift;
    bool spaceHeld = false;
    Qt::MouseButton panButton = Qt::NoButton;
    QPointF panStart;
    QString dragName;
    QPointF dragStart;
    bool dragLabel = false;
    QPointF origin;
    double pixelsPerUnit = 0;
    bool dragging = false;
    QList<qint64> dragGroup;
    struct LabelDrag { QString name; QPointF offset; };
    QList<LabelDrag> dragLabels;
    bool marquee = false;
    QPointF marqueeEnd;
    QList<qint64> marqueeBase;
    Qt::KeyboardModifiers marqueeModifiers;
};
