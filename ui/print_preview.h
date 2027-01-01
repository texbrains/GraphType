#pragma once

#include <QDialog>
#include <QList>
#include <QPageSize>
#include <QRectF>
#include <QPrinter>
#include <QStringList>

#include <array>

class Canvas;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QPushButton;
class QPrintPreviewWidget;
class QSpinBox;
class QWidget;

// One dialog owns the destination, crop and page geometry. Preview and final
// output use the same QPrinter and Canvas::printPage renderer.
class PrintPreview final : public QDialog {
    Q_OBJECT
public:
    PrintPreview(QWidget *parent, const Canvas &canvas, QPrinter &printer,
                 QRectF region, double width, double documentMm = 0.,
                 QStringList protectedNativePaths = {});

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
    void print();
    bool destinationValid() const;
    bool pdfDestination() const;

    const Canvas &canvas;
    QPrinter &printer;
    const QRectF automaticRegion;
    const QRectF viewportRegion;
    QRectF region;
    const double mmPerWorldUnit;
    const QStringList protectedNativePaths;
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
    QList<QPageSize> pageSizes;
    double physicalWidth = 0.; // Exact original width until the user changes it.
    double physicalHeight = 0.;
    bool layoutValid = true;
    bool previewValid = false;
    bool synchronizing = false;
};
