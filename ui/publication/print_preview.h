#pragma once

#include <QDialog>
#include <QJsonObject>
#include <QList>
#include <QPageSize>
#include <QRectF>
#include <QPrinter>
#include <QStringList>

#include <array>
#include <functional>

class Canvas;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QPushButton;
class QPrintPreviewWidget;
class QSpinBox;
class QWidget;

// One dialog owns the destination, crop and page geometry. Native printers
// use QPrinter and Canvas::printPage; built-in PDF uses the Rust publication
// engine with the same selected paper, crop, placement and physical scale.
class PrintPreview final : public QDialog {
    Q_OBJECT
public:
    using PdfReply = std::function<void(const QJsonObject &)>;
    using PdfRequest = std::function<void(const QJsonObject &, PdfReply)>;

    PrintPreview(QWidget *parent, const Canvas &canvas, QPrinter &printer,
                 QRectF region, double width, double documentMm = 0.,
                 QStringList protectedNativePaths = {}, PdfRequest requestPdf = {});

    double drawingWidth() const;
    bool canPrint() const;
    static bool fits(const QPrinter &printer, QRectF region, double width);

private:
    void changeDestination();
    void loadDeviceCapabilities();
    void syncLayout();
    void changeLayout();
    void changeRegion();
    void refresh();
    void refreshZoom();
    void print();
    QJsonObject pdfCommand() const;
    void savePdf(const QString &path);
    void savingPdf(bool saving);
    void pdfFailed(const QString &message);
    bool destinationValid() const;
    bool pdfDestination() const;

    const Canvas &canvas;
    QPrinter &printer;
    const QRectF automaticRegion;
    const QRectF viewportRegion;
    QRectF region;
    const double mmPerWorldUnit;
    const QStringList protectedNativePaths;
    const PdfRequest requestPdf;
    QPrintPreviewWidget *preview = nullptr;
    QComboBox *destination = nullptr;
    QSpinBox *copies = nullptr;
    QComboBox *paper = nullptr;
    QComboBox *orientation = nullptr;
    QComboBox *regionMode = nullptr;
    QWidget *customRegion = nullptr;
    std::array<QDoubleSpinBox *, 4> regionFields{};
    QComboBox *scale = nullptr;
    QDoubleSpinBox *width = nullptr;
    QDoubleSpinBox *height = nullptr;
    std::array<QDoubleSpinBox *, 4> margins{};
    QLabel *status = nullptr;
    QPushButton *printButton = nullptr;
    QPushButton *fitButton = nullptr;
    QPushButton *zoomOutButton = nullptr;
    QPushButton *zoomInButton = nullptr;
    QLabel *zoomPercent = nullptr;
    QWidget *controlPanel = nullptr;
    QList<QPageSize> pageSizes;
    double physicalWidth = 0.; // Exact original width until the user changes it.
    double physicalHeight = 0.;
    bool layoutValid = true;
    bool previewValid = false;
    bool synchronizing = false;
    bool saving = false;
};
