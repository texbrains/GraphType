cmake_minimum_required(VERSION 3.24)
project(GraphType LANGUAGES CXX)

find_package(Qt6 6.12...<6.13 REQUIRED COMPONENTS Widgets Svg LinguistTools PrintSupport)
message(STATUS "GraphType desktop Qt ${Qt6_VERSION}")
if(DEFINED GRAPHTYPE_CI_QT AND NOT Qt6_VERSION VERSION_EQUAL GRAPHTYPE_CI_QT)
    message(FATAL_ERROR "CI requires Qt ${GRAPHTYPE_CI_QT}, found ${Qt6_VERSION}")
endif()
find_program(CARGO cargo REQUIRED)
include(CTest)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Put the CLI and the desktop executable side by side on every platform.
set(profile "$<IF:$<CONFIG:Debug>,debug,release>")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/rust/${profile}")
add_custom_target(GraphTypeEngine
    COMMAND "${CARGO}" build --locked --target-dir "${CMAKE_BINARY_DIR}/rust"
            "$<$<NOT:$<CONFIG:Debug>>:--release>"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMAND_EXPAND_LISTS VERBATIM
)

# The process/session, document I/O and diagnostics layer depends only on Qt Core.
add_library(GraphTypeSession STATIC
    ui/session/engine.cpp ui/session/engine.h
    ui/session/session.cpp ui/session/session.h ui/session/snapshot.cpp
    ui/support/profile.cpp ui/support/profile.h
    ui/support/diagnostics.cpp ui/support/diagnostics.h
    ui/document/document_io.cpp ui/document/document_io.h ui/document/source_policy.h
    ui/document/recovery.cpp ui/document/recovery.h
)
target_compile_features(GraphTypeSession PUBLIC cxx_std_23)
target_include_directories(GraphTypeSession PUBLIC ui ui/session ui/support ui/document)
target_link_libraries(GraphTypeSession PUBLIC Qt6::Core)

# The desktop workspace, editor and publication controls share one session.
# Public include directories preserve the existing flat header interface used
# by the desktop executable, tests and drag benchmark.
add_library(GraphTypeUi STATIC
    ui/workspace/studio.cpp ui/workspace/studio.h ui/workspace/feedback.cpp ui/workspace/feedback.h ui/workspace/layout.cpp
    ui/workspace/theme.cpp ui/workspace/theme.h ui/workspace/translations.h ui/workspace/window_placement.h
    ui/commands/commands.cpp ui/commands/palette.cpp ui/commands/deletion.cpp ui/commands/selection.cpp
    ui/commands/clipboard.cpp ui/commands/snap_controls.cpp
    ui/inspector/inspector.cpp ui/inspector/inspector.h ui/inspector/tree_roles.h
    ui/inspector/object_tree.cpp ui/inspector/properties.cpp
    ui/editor/source_editor.cpp ui/editor/source_editor.h
    ui/canvas/canvas.cpp ui/canvas/canvas.h ui/canvas/painting.cpp ui/canvas/interaction.cpp ui/canvas/drawing_gesture.cpp ui/canvas/drawing_roles.cpp ui/canvas/label_paths.h ui/canvas/paper_chrome.h
    ui/canvas/snapping.cpp ui/canvas/snapping.h ui/canvas/snap_interaction.cpp
    ui/dialogs/style_editor.cpp ui/dialogs/style_editor.h ui/dialogs/math_dialog.cpp ui/dialogs/math_preview.h ui/dialogs/plane_curve_fields.h ui/dialogs/region_input.h ui/dialogs/curve_operation_input.h
    ui/document/native_files.cpp ui/document/native_file.h
    ui/document/file_drop.cpp ui/document/recover_drawings.cpp
    ui/publication/publication_files.cpp ui/publication/print_preview.cpp
    ui/publication/print_preview.h ui/publication/publication_destination.h
    ui/platform/file_association.cpp ui/platform/file_association.h
    ui/icons/icons.cpp ui/icons/icons.h
)
target_include_directories(GraphTypeUi PUBLIC
    ui/workspace ui/inspector ui/dialogs ui/publication ui/platform
)
qt_add_translations(GraphTypeUi
    SOURCE_TARGETS GraphTypeUi GraphTypeSession
    SOURCES ui/main.cpp
    TS_FILES ui/i18n/graphtype_zh_CN.ts
    LUPDATE_OPTIONS -locations none -no-obsolete)

qt_add_resources(GraphTypeUi "graphtype_brand"
    PREFIX "/" BASE "ui/icons" FILES ui/icons/texbrains.svg ui/icons/wordmark.svg)

qt_add_resources(GraphTypeUi "graphtype_examples"
    PREFIX "/examples" BASE "examples" FILES
    examples/complete_quadrilateral.gtype examples/feuerbach.gtype examples/functions.gtype examples/geometry_numeric.txt examples/curves.gtype examples/plane_curves.txt examples/paths.gtype examples/regions.gtype examples/curve_operations.gtype examples/catenoid.gtype examples/midline.txt examples/measurements.txt examples/similar.txt examples/inscribed.txt
    examples/tangents.txt examples/orthocenter.txt
    examples/triangle.txt examples/circles.txt examples/incline.txt examples/axes.txt)

target_link_libraries(GraphTypeUi PUBLIC GraphTypeSession Qt6::Widgets Qt6::Svg Qt6::PrintSupport)
if(MSVC)
    target_compile_options(GraphTypeSession PUBLIC "$<$<COMPILE_LANGUAGE:CXX>:/utf-8;/W4;/permissive->")
else()
    target_compile_options(GraphTypeSession PUBLIC -Wall -Wextra -Wpedantic)
endif()

add_executable(GraphTypeStudio WIN32 ui/main.cpp)
target_link_libraries(GraphTypeStudio PRIVATE GraphTypeUi)
add_dependencies(GraphTypeStudio GraphTypeEngine)
if(WIN32)
    enable_language(RC)
    target_sources(GraphTypeStudio PRIVATE ui/windows_resources.rc)
    set_property(SOURCE ui/windows_resources.rc APPEND PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/ui/icons/graphtype-app.ico")
    target_include_directories(GraphTypeStudio PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/ui")
    target_link_libraries(GraphTypeUi PUBLIC advapi32 shell32)
endif()

add_executable(GraphTypeBenchmark EXCLUDE_FROM_ALL benchmarks/drag.cpp)
target_include_directories(GraphTypeBenchmark PRIVATE tests/ui)
target_link_libraries(GraphTypeBenchmark PRIVATE GraphTypeUi)
add_dependencies(GraphTypeBenchmark GraphTypeEngine)

if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test)
    add_executable(GraphTypeEngineTests tests/ui/engine_tests.cpp)
    target_link_libraries(GraphTypeEngineTests PRIVATE GraphTypeSession)
    add_dependencies(GraphTypeEngineTests GraphTypeEngine)
    add_test(NAME engine COMMAND GraphTypeEngineTests)
    add_executable(GraphTypeSessionTests tests/ui/session_tests.cpp)
    target_link_libraries(GraphTypeSessionTests PRIVATE GraphTypeSession)
    add_test(NAME session COMMAND GraphTypeSessionTests)
    add_executable(GraphTypeAutosaveTests tests/ui/autosave_tests.cpp)
    target_link_libraries(GraphTypeAutosaveTests PRIVATE GraphTypeSession)
    add_test(NAME autosave COMMAND GraphTypeAutosaveTests)
    add_executable(GraphTypeDiagnosticsTests tests/ui/diagnostics_tests.cpp)
    target_link_libraries(GraphTypeDiagnosticsTests PRIVATE GraphTypeSession)
    add_test(NAME diagnostics COMMAND GraphTypeDiagnosticsTests)
    add_executable(GraphTypeSmoke
        tests/ui/smoke.cpp tests/ui/interaction_tests.cpp tests/ui/object_tests.cpp
        tests/ui/construction_tests.cpp tests/ui/style_tests.cpp tests/ui/feedback_tests.cpp tests/ui/theme_tests.cpp tests/ui/review_closeout_tests.cpp tests/ui/measurement_tests.cpp
        tests/ui/recovery_tests.cpp tests/ui/autosave_dialog_tests.cpp tests/ui/test_helpers.h
        tests/ui/window_placement_tests.cpp tests/ui/source_folding_tests.cpp tests/ui/source_policy_tests.cpp tests/ui/document_transaction_tests.cpp tests/ui/diagnostic_bundle_tests.cpp tests/ui/numerical_tests.cpp
        tests/ui/publication_region_tests.cpp tests/ui/free_canvas_tests.cpp
        tests/ui/language_switch_tests.cpp tests/ui/multi_inspector_tests.cpp tests/ui/p0_batch_tests.cpp tests/ui/arrangement_tests.cpp tests/ui/snapping_tests.cpp tests/ui/print_preview_tests.cpp tests/ui/file_drop_tests.cpp tests/ui/file_association_tests.cpp)
    target_link_libraries(GraphTypeSmoke PRIVATE GraphTypeUi Qt6::Test)
    add_dependencies(GraphTypeSmoke GraphTypeEngine GraphTypeStudio)
    add_test(NAME desktop COMMAND GraphTypeSmoke --language en)
    add_test(NAME desktop_zh COMMAND GraphTypeSmoke --language zh_CN)
    add_test(NAME theme_hidpi COMMAND GraphTypeSmoke --language zh_CN)
    set_tests_properties(theme_hidpi PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_SCALE_FACTOR=2;GRAPHTYPE_TEST_THEME_ONLY=1;GRAPHTYPE_TEST_THEME_START=dark")
    # Keep keyboard and popup focus inside the test process on unattended runners.
    set_tests_properties(desktop desktop_zh PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    if(WIN32)
        target_sources(GraphTypeSmoke PRIVATE tests/ui/emf_playback_tests.cpp)
        target_link_libraries(GraphTypeSmoke PRIVATE gdiplus gdi32)
        set_tests_properties(engine session autosave diagnostics desktop desktop_zh theme_hidpi PROPERTIES ENVIRONMENT_MODIFICATION
            "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>;QT_QPA_FONTDIR=set:$ENV{WINDIR}/Fonts")
    endif()
endif()
