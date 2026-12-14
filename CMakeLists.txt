cmake_minimum_required(VERSION 3.21)

project(Gazer
    VERSION 0.7.14
    DESCRIPTION "Gaze input mapper: Tobii Eye Tracker 5 → dwell pages + virtual controllers"
    LANGUAGES CXX
)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
set(CMAKE_AUTOUIC ON)

option(GAZER_USE_TOBII "Build Tobii Stream Engine integration (runtime DLL load)" ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Widgets OpenGL Quick Svg Test Multimedia Network)

# AUTOMOC may invoke the compiler by basename. Keep MinGW on PATH even when
# the parent shell did not export it (`cmake --build` / ninja autogen).
if(WIN32 AND CMAKE_CXX_COMPILER)
    get_filename_component(GAZER_CXX_BIN "${CMAKE_CXX_COMPILER}" DIRECTORY)
    if(EXISTS "${GAZER_CXX_BIN}")
        set(ENV{PATH} "${GAZER_CXX_BIN};$ENV{PATH}")
    endif()
endif()

set(GAZER_TOBII_INCLUDE_DIR "${CMAKE_SOURCE_DIR}/third_party")
set(GAZER_TOBII_EFFECTIVE OFF)

if(GAZER_USE_TOBII)
    if(EXISTS "${GAZER_TOBII_INCLUDE_DIR}/tobii.h")
        set(GAZER_TOBII_EFFECTIVE ON)
        message(STATUS "Tobii Stream Engine headers: ${GAZER_TOBII_INCLUDE_DIR}")
    endif()
endif()

# gazer-core through cxx. Windows CI and local builds use Qt's MinGW gcc, not MSVC.
# Set the triple before Corrosion's FindRust caches a host default (often msvc).
if(WIN32 AND NOT MSVC)
    set(Rust_CARGO_TARGET "x86_64-pc-windows-gnu" CACHE STRING
        "Rust target triple for the Qt MinGW toolchain" FORCE)
    message(STATUS "Rust target for Qt MinGW: ${Rust_CARGO_TARGET}")
endif()

include(FetchContent)
# v0.5.2 (CMake 3.15+). v0.6 requires CMake 3.22, above this project's minimum.
# The patch gives cargo a real stamp and copies cxxbridge.exe onto the path
# Ninja records, so an unchanged tree does not rebuild.
set(_gazer_corrosion_patch "${CMAKE_CURRENT_SOURCE_DIR}/cmake/CorrosionIncremental.patch")
FetchContent_Declare(
    Corrosion
    GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
    GIT_TAG v0.5.2
    PATCH_COMMAND ${CMAKE_COMMAND}
        -DPATCH=${_gazer_corrosion_patch}
        -DSOURCE=<SOURCE_DIR>
        -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/ApplyCorrosionPatch.cmake"
)
set(CORROSION_BUILD_TESTS OFF CACHE BOOL "" FORCE)
FetchContent_MakeAvailable(Corrosion)

corrosion_import_crate(MANIFEST_PATH "${CMAKE_SOURCE_DIR}/gazer-core-ffi/Cargo.toml")
# Empty hook. Ninja treats a phony with no inputs as dirty until this path
# exists, and that dirties the archive copy on every build.
if(NOT EXISTS "${CMAKE_BINARY_DIR}/cargo-prebuild_gazer_core_ffi")
    file(WRITE "${CMAKE_BINARY_DIR}/cargo-prebuild_gazer_core_ffi" "")
endif()
corrosion_add_cxxbridge(gazer_core_ffi_cxx
    CRATE gazer_core_ffi
    FILES lib.rs)
target_include_directories(gazer_core_ffi_cxx PUBLIC
    "${CMAKE_SOURCE_DIR}/gazer-core-ffi/include")
# 0.5 links the staticlib PRIVATE, which does not reach the final executable.
target_link_libraries(gazer_core_ffi_cxx PUBLIC gazer_core_ffi)
set_target_properties(gazer_core_ffi_cxx PROPERTIES
    CXX_STANDARD 20
    CXX_STANDARD_REQUIRED ON
    CXX_EXTENSIONS OFF
    AUTOMOC OFF
    AUTOUIC OFF
    AUTORCC OFF)
# lib.cpp includes rust/cxx.h, which a sibling custom command writes. Tie the
# compile to that header so Ninja cannot start it first.
set(GAZER_FFI_CXX_DIR "${CMAKE_CURRENT_BINARY_DIR}/corrosion_generated/cxxbridge/gazer_core_ffi_cxx")
set_source_files_properties(
    "${GAZER_FFI_CXX_DIR}/src/lib.cpp"
    PROPERTIES
        GENERATED TRUE
        OBJECT_DEPENDS "${GAZER_FFI_CXX_DIR}/include/rust/cxx.h")
set_source_files_properties(
    "${GAZER_FFI_CXX_DIR}/include/rust/cxx.h"
    "${GAZER_FFI_CXX_DIR}/include/gazer_core_ffi_cxx/lib.h"
    PROPERTIES GENERATED TRUE)
# HarperLint.cpp includes the generated cxx header. Every target that compiles
# it (Gazer, GazerSpeechTests, GazerPageTests) waits for that header.
set_source_files_properties(
    src/assist/HarperLint.cpp
    src/assist/HarperClient.cpp
    src/assist/ComposeBuffer.cpp
    tests/HarperLintTest.cpp
    PROPERTIES
        OBJECT_DEPENDS "${GAZER_FFI_CXX_DIR}/include/gazer_core_ffi_cxx/lib.h")


set(GAZER_SOURCES
    src/main.cpp
    src/app/Application.cpp
    src/app/ActionDispatcher.cpp
    src/app/ActionSequence.cpp
    src/app/AppSettings.cpp
    src/app/AppSettingsIo.cpp
    src/app/AppSettingsTheme.cpp
    src/app/SettingsCatalog.cpp
    src/app/SettingsDefaults.cpp
    src/app/SettingsDefaultsEdit.cpp
    src/app/UpdateRelease.cpp
    src/app/AppUpdater.cpp
    src/app/ActiveStateResolver.cpp
    src/app/GazeRouter.cpp
    src/app/GazerServices.cpp
    src/app/SettingsUi.cpp
    src/app/SettingsNumpad.cpp
    src/app/SettingsArrayEditor.cpp
    src/app/SettingsColorPicker.cpp
    src/app/SettingsHexEditor.cpp
    src/app/SettingsSpeechKey.cpp
    src/app/SettingsSpeechOutput.cpp
    src/app/SettingsSliderGaze.cpp
    src/app/SettingsScroll.cpp
    src/app/SettingsCommands.cpp
    src/app/SettingsHeadPose.cpp
    src/app/SettingsLookTo.cpp
    src/app/SettingsLookToPie.cpp
    src/app/SettingsHarper.cpp
    src/app/CommandRegistry.cpp
    src/app/InboundActions.cpp
    src/app/ActionChannel.cpp
    src/app/GuardApp.cpp
    src/app/ComposeUi.cpp
    src/app/ComposeAutoType.cpp
    src/app/ComposeBorrow.cpp
    src/app/ComposeVoices.cpp
    src/app/ComposeSoundboard.cpp
    src/app/ComposeItemEdit.cpp
    src/app/ComposeForm.cpp
    src/app/ComposeFieldEdit.cpp
    src/app/ComposeRail.cpp
    src/app/ComposeSearch.cpp
    src/app/ComposeStyles.cpp
    src/app/ComposeTags.cpp
    src/app/ComposeHistory.cpp
    src/app/ComposeFiles.cpp
    src/app/ComposeFilesWindow.cpp
    src/app/ComposeFileDialog.cpp
    src/app/ComposeListScroll.cpp
    src/app/ComposePhraseCaret.cpp
    src/app/ComposeStyleChip.cpp
    src/app/ComposePredict.cpp
    src/app/ComposeHarper.cpp
    src/assist/ComposeCommands.cpp
    src/core/TrackerMouse.cpp
    src/core/TrackerTobii.cpp
    src/core/TrackingWatch.cpp
    src/core/TobiiPumpHealth.cpp
    src/core/StreamEngineLib.cpp
    src/layout/PageDim.cpp
    src/layout/PageDimMesh.cpp
    src/layout/PageActionParse.cpp
    src/layout/PageActionParseFields.cpp
    src/layout/PageLoader.cpp
    src/layout/PageResolve.cpp
    src/layout/PageDetector.cpp
    src/layout/PageHit.cpp
    src/layout/KeyGravity.cpp
    src/layout/PageCompose.cpp
    src/layout/PageSession.cpp
    src/layout/PageSessionAttach.cpp
    src/layout/PageSessionNav.cpp
    src/layout/PageSessionChrome.cpp
    src/layout/PageSessionGaze.cpp
    src/layout/PageWriter.cpp
    src/layout/PageEdit.cpp
    src/layout/PageCatalog.cpp
    src/layout/DwellStateMachine.cpp
    src/input/KeyboardInjector.cpp
    src/input/KeyStateManager.cpp
    src/input/InjectGate.cpp
    src/input/KeyGlyphs.cpp
    src/input/MouseInjector.cpp
    src/input/PixelScroller.cpp
    src/input/VirtualGamepad.cpp
    src/input/VigemLib.cpp
    src/input/VigemDiscovery.cpp
    src/input/VigemRelease.cpp
    src/input/VigemInstaller.cpp
    src/input/InputService.cpp
    src/mapping/MappingLoader.cpp
    src/mapping/MappingEngine.cpp
    src/mapping/HeadPoseCurve.cpp
    src/assist/TtsService.cpp
    src/assist/ElevenRequest.cpp
    src/assist/VoiceStyles.cpp
    src/assist/VoiceCatalog.cpp
    src/assist/SoundboardStore.cpp
    src/assist/SoundboardAction.cpp
    src/assist/SoundboardWorkspace.cpp
    src/assist/SpeechHistory.cpp
    src/assist/Mp3File.cpp
    src/assist/SpeechEngine.cpp
    src/assist/WsFrame.cpp
    src/assist/DialogueSocket.cpp
    src/assist/PcmStreamPlayer.cpp
    src/assist/ClipPlayer.cpp
    src/assist/AudioOutput.cpp
    src/assist/ClipBoost.cpp
    src/assist/SystemVolume.cpp
    src/assist/VolumeBoard.cpp
    src/assist/ComposeBuffer.cpp
    src/assist/HarperLint.cpp
    src/assist/HarperClient.cpp
    src/assist/SpeechSecrets.cpp
    src/assist/ElevenClient.cpp
    src/assist/ElevenHttp.cpp
    src/assist/PcmFx.cpp
    src/predict/PredictModel.cpp
    src/predict/PredictBeam.cpp
    src/predict/PredictScore.cpp
    src/predict/PredictBlob.cpp
    src/predict/PredictNext.cpp
    src/predict/CharPrior.cpp
    src/predict/TypingContext.cpp
    src/assist/AhkLauncher.cpp
    src/assist/ChildProcess.cpp
    src/assist/SidecarHost.cpp
    src/assist/LookToScroll.cpp
    src/assist/LookToOverlay.cpp
    src/assist/LookToMaps.cpp
    src/assist/HeadPoseMapper.cpp
    src/assist/ComboMouse.cpp
    src/assist/PieOverlay.cpp
    src/assist/MouseDwellMove.cpp
    src/assist/MouseDwellMoveMag.cpp
    src/assist/MouseLeftDrag.cpp
    src/assist/MouseAssistState.cpp
    src/assist/GazeReticle.cpp
    src/assist/GazeMouseFollow.cpp
    src/assist/AssistSession.cpp
    src/assist/AssistCommands.cpp
    src/assist/ActionLoopService.cpp
    src/ui/PreviewWindow.cpp
    src/ui/HeadPreviewRenderer.cpp
    src/ui/PreviewGeometry.cpp
    src/ui/StlMesh.cpp
    src/ui/PageHostWindow.cpp
    src/ui/PageHostWindowFrame.cpp
    src/ui/BoardPaint.cpp
    src/ui/SliderTrack.cpp
    src/ui/ColorField.cpp
    src/ui/PoseChart.cpp
    src/ui/ScrollBar.cpp
    src/ui/GlassBackdrop.cpp
    src/ui/TrayIcon.cpp
    src/ui/MagnifierOverlay.cpp
    src/ui/DwellSuspendOverlay.cpp
    src/ui/RescueOverlay.cpp
    src/ui/TrackingLossOverlay.cpp
    src/ui/SplashOverlay.cpp
    src/ui/SplashOverlayPaint.cpp
    src/ui/Theme.cpp
    src/ui/ThemeScheme.cpp
    src/ui/MaterialPalette.cpp
    src/ui/KeySymbols.cpp
    src/ui/MaterialIcons.cpp
    src/app/IconCatalog.cpp
    src/ui/PickStyle.cpp
    src/editor/LayoutEditorSession.cpp
    src/editor/LayoutEditorSessionIo.cpp
    src/editor/LayoutEditorSessionEdit.cpp
    src/editor/LayoutEditorKeyboard.cpp
    src/editor/LayoutEditorCanvas.cpp
    src/editor/LayoutEditorCanvasPaint.cpp
    src/editor/LayoutEditorCanvasInteract.cpp
    src/editor/LayoutEditorIcons.cpp
    src/editor/LayoutEditorMenu.cpp
    src/editor/LayoutEditorStyle.cpp
    src/editor/LayoutEditorCodeView.cpp
    src/editor/LayoutEditorToolbox.cpp
    src/editor/LayoutEditorFields.cpp
    src/editor/LayoutEditorFieldsGroups.cpp
    src/editor/LayoutEditorProperties.cpp
    src/editor/LayoutEditorPropertiesFill.cpp
    src/editor/LayoutEditorWindow.cpp
    src/editor/LayoutEditorWindowFile.cpp
    src/editor/LayoutEditorXmlHighlight.cpp
    src/utils/WinOverlay.cpp
    src/utils/AppDirs.cpp
    src/utils/CrashDump.cpp
    src/utils/Log.cpp
    src/utils/Heartbeat.cpp
    src/utils/SessionWatch.cpp
    src/utils/WinProcess.cpp
)

set(GAZER_HEADERS
    src/app/Application.h
    src/app/ActionDispatcher.h
    src/app/ActionSequence.h
    src/app/AppSettings.h
    src/app/ActiveStateResolver.h
    src/app/GazeRouter.h
    src/app/GazerServices.h
    src/app/SettingsUi.h
    src/app/SettingsPageBuild.h
    src/app/SettingsUiInternal.h
    src/app/CommandRegistry.h
    src/app/InboundActions.h
    src/app/ActionChannel.h
    src/app/GuardApp.h
    src/app/ComposeUi.h
    src/assist/ComposeCommands.h
    src/assist/VoiceCatalog.h
    src/assist/SoundboardStore.h
    src/assist/SpeechHistory.h
    src/core/GazePoint.h
    src/core/HeadPose.h
    src/core/ITracker.h
    src/core/TrackerMouse.h
    src/core/TrackerTobii.h
    src/core/StreamEngineLib.h
    src/layout/PageTypes.h
    src/layout/PageXml.h
    src/layout/PageBox.h
    src/layout/RoundBox.h
    src/layout/ChromeBlur.h
    src/layout/ProgressStyle.h
    src/layout/PageDim.h
    src/layout/PageActionParse.h
    src/layout/PageLoader.h
    src/layout/PageResolve.h
    src/layout/PageNav.h
    src/layout/PageDetector.h
    src/layout/PageHit.h
    src/layout/PageSession.h
    src/layout/PageWriter.h
    src/layout/PageEdit.h
    src/layout/PageCatalog.h
    src/layout/DwellStateMachine.h
    src/layout/InvalidGazeGrace.h
    src/input/InputTypes.h
    src/input/KeyboardInjector.h
    src/input/KeyStateManager.h
    src/input/KeyGlyphs.h
    src/input/MouseInjector.h
    src/input/PixelScroller.h
    src/input/VirtualGamepad.h
    src/input/VigemLib.h
    src/input/InputService.h
    src/mapping/MappingTypes.h
    src/mapping/MappingLoader.h
    src/mapping/MappingEngine.h
    src/mapping/HeadPoseTypes.h
    src/mapping/HeadPoseCurve.h
    src/assist/TtsService.h
    src/assist/ElevenRequest.h
    src/assist/SpeechEngine.h
    src/assist/WsFrame.h
    src/assist/DialogueSocket.h
    src/assist/PcmRate.h
    src/assist/PcmWav.h
    src/assist/PcmStreamPlayer.h
    src/assist/ClipPlayer.h
    src/assist/ClipBoost.h
    src/assist/AudioGain.h
    src/assist/AudioOutput.h
    src/assist/SystemVolume.h
    src/assist/ComposeBuffer.h
    src/predict/WordPredictor.h
    src/predict/CharPrior.h
    src/predict/TypingContext.h
    src/layout/KeyGravity.h
    src/assist/SpeechSecrets.h
    src/assist/ElevenClient.h
    src/assist/ElevenHttp.h
    src/assist/PcmFx.h
    src/assist/AhkLauncher.h
    src/assist/ChildProcess.h
    src/assist/SidecarHost.h
    src/assist/LookToScroll.h
    src/assist/LookToOverlay.h
    src/assist/LookToMap.h
    src/assist/LookToMaps.h
    src/assist/HeadPoseMapper.h
    src/assist/ComboMouse.h
    src/assist/ComboMouseHit.h
    src/assist/PieOverlay.h
    src/assist/LtsSpeed.h
    src/assist/LtsIndicator.h
    src/assist/LtsScrollMode.h
    src/assist/LtsMenu.h
    src/assist/MouseDwellMove.h
    src/assist/MouseLeftDrag.h
    src/assist/MouseAssistState.h
    src/assist/GazeReticle.h
    src/assist/GazeMouseFollow.h
    src/assist/AssistSession.h
    src/assist/AssistCommands.h
    src/assist/ActionLoopService.h
    src/assist/GazeDwellTracker.h
    src/assist/GazeFollowProfile.h
    src/assist/GazeFollowStickiness.h
    src/assist/MagLayout.h
    src/ui/PreviewWindow.h
    src/ui/HeadPreviewRenderer.h
    src/ui/PreviewGeometry.h
    src/ui/StlMesh.h
    src/ui/PageHostWindow.h
    src/ui/BoardPaint.h
    src/ui/ProgressVisuals.h
    src/ui/ProgressPaint.h
    src/ui/SliderTrack.h
    src/ui/PoseChart.h
    src/ui/ColorField.h
    src/ui/ScrollBar.h
    src/ui/GlassBackdrop.h
    src/ui/TrayIcon.h
    src/ui/MagnifierOverlay.h
    src/ui/DwellSuspendOverlay.h
    src/ui/SplashOverlay.h
    src/ui/OverlaySurface.h
    src/ui/AppIcon.h
    src/ui/KeySymbols.h
    src/ui/Theme.h
    src/ui/PickStyle.h
    src/ui/ThemeScheme.h
    src/ui/MaterialPalette.h
    src/editor/LayoutEditorSession.h
    src/editor/LayoutEditorKeyboard.h
    src/editor/LayoutEditorCanvas.h
    src/editor/LayoutEditorIcons.h
    src/editor/LayoutEditorMenu.h
    src/editor/LayoutEditorStyle.h
    src/editor/LayoutEditorCodeView.h
    src/editor/LayoutEditorToolbox.h
    src/editor/LayoutEditorFields.h
    src/editor/LayoutEditorProperties.h
    src/editor/LayoutEditorWindow.h
    src/editor/LayoutEditorXmlHighlight.h
    src/utils/Log.h
    src/utils/AtomicFile.h
    src/utils/ScreenCaptureMode.h
    src/utils/WinOverlay.h
    src/utils/ScreenGrab.h
    src/utils/AppDirs.h
    src/utils/CrashDump.h
    src/utils/Heartbeat.h
    src/utils/SessionWatch.h
    src/utils/WinProcess.h
    src/input/InjectGate.h
    src/ui/RescueOverlay.h
    src/ui/TrackingLossOverlay.h
    src/core/TrackingWatch.h
    src/core/TobiiPumpHealth.h
    src/app/SettingsInstallPolicy.h
)

add_executable(Gazer WIN32
    ${GAZER_SOURCES}
    ${GAZER_HEADERS}
)

# Embed gazer.ico and the application manifest. uiAccess stays false here so
# .\build\Gazer.exe still starts; the MSI restamps the staged copy to true.
if(WIN32)
    set(GAZER_UIACCESS_XML "false")
    set(GAZER_VERSION_FOUR "${PROJECT_VERSION}.0")
    configure_file(
        "${CMAKE_SOURCE_DIR}/packaging/Gazer.exe.manifest.in"
        "${CMAKE_CURRENT_BINARY_DIR}/gazer.exe.manifest"
        @ONLY
    )
    set(GAZER_ICON_PATH "${CMAKE_SOURCE_DIR}/resources/icons/gazer.ico")
    file(TO_CMAKE_PATH "${GAZER_ICON_PATH}" GAZER_ICON_PATH)
    string(REPLACE "\\" "/" GAZER_ICON_PATH "${GAZER_ICON_PATH}")
    set(GAZER_MANIFEST_PATH "${CMAKE_CURRENT_BINARY_DIR}/gazer.exe.manifest")
    file(TO_CMAKE_PATH "${GAZER_MANIFEST_PATH}" GAZER_MANIFEST_PATH)
    string(REPLACE "\\" "/" GAZER_MANIFEST_PATH "${GAZER_MANIFEST_PATH}")
    configure_file(
        "${CMAKE_SOURCE_DIR}/resources/icons/gazer.rc.in"
        "${CMAKE_CURRENT_BINARY_DIR}/gazer_icon.rc"
        @ONLY
    )
    target_sources(Gazer PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/gazer_icon.rc")
    if(MSVC)
        # Our .rc already has RT_MANIFEST; do not let the linker add a second one.
        target_link_options(Gazer PRIVATE "/MANIFEST:NO")
    endif()
endif()

target_include_directories(Gazer PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${GAZER_TOBII_INCLUDE_DIR}
)

if(GAZER_TOBII_EFFECTIVE)
    target_compile_definitions(Gazer PRIVATE GAZER_USE_TOBII=1)
else()
    target_compile_definitions(Gazer PRIVATE GAZER_USE_TOBII=0)
endif()

target_link_libraries(Gazer PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Widgets
    Qt6::OpenGL
    Qt6::Quick
    Qt6::Svg
    Qt6::Multimedia
    Qt6::Network
    gazer_core_ffi_cxx
)

if(WIN32)
    target_link_libraries(Gazer PRIVATE user32 advapi32 ole32 oleaut32 uuid sapi crypt32 wintrust shell32 wtsapi32 mfplat mfreadwrite mfuuid)
endif()

add_custom_command(TARGET Gazer POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E rm -rf
        "$<TARGET_FILE_DIR:Gazer>/resources/layouts"
    COMMAND ${CMAKE_COMMAND} -E copy_directory
        "${CMAKE_SOURCE_DIR}/resources"
        "$<TARGET_FILE_DIR:Gazer>/resources"
    COMMAND ${CMAKE_COMMAND} -E rm -f
        "$<TARGET_FILE_DIR:Gazer>/tobii_stream_engine.dll"
)

set(_vigem_dll_candidates
    "$ENV{GAZER_VIGEM_DLL}"
    "${CMAKE_SOURCE_DIR}/third_party/ViGEmClient.dll"
    "$ENV{ProgramFiles}/Nefarius Software Solutions/ViGEm Client/ViGEmClient.dll"
)
foreach(_dll IN LISTS _vigem_dll_candidates)
    if(_dll AND EXISTS "${_dll}")
        add_custom_command(TARGET Gazer POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E copy_if_different
                "${_dll}"
                "$<TARGET_FILE_DIR:Gazer>/ViGEmClient.dll"
        )
        break()
    endif()
endforeach()

if(WIN32)
    # Keep runtime deps next to Gazer.exe (Qt6Quick pulls Qml).
    # Without this, a fresh build silently fails at process start with STATUS_DLL_NOT_FOUND.
    find_program(WINDEPLOYQT_EXECUTABLE NAMES windeployqt HINTS "${Qt6_DIR}/../../../bin")
    if(WINDEPLOYQT_EXECUTABLE)
        add_custom_command(TARGET Gazer POST_BUILD
            COMMAND "${WINDEPLOYQT_EXECUTABLE}"
                --no-translations
                --no-compiler-runtime
                "$<TARGET_FILE:Gazer>"
            COMMENT "Deploying Qt runtime DLLs beside Gazer.exe"
        )
        # --no-compiler-runtime skips MinGW's libstdc++ / libgcc / winpthread.
        # Without them next to Gazer.exe, a shell that does not have mingw on PATH
        # exits instantly (WIN32 subsystem: no console error).
        if(CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
            get_filename_component(_mingw_bin "${CMAKE_CXX_COMPILER}" DIRECTORY)
            foreach(_dll IN ITEMS libgcc_s_seh-1.dll libstdc++-6.dll libwinpthread-1.dll)
                if(EXISTS "${_mingw_bin}/${_dll}")
                    add_custom_command(TARGET Gazer POST_BUILD
                        COMMAND ${CMAKE_COMMAND} -E copy_if_different
                            "${_mingw_bin}/${_dll}"
                            "$<TARGET_FILE_DIR:Gazer>/${_dll}"
                    )
                endif()
            endforeach()
        endif()
        add_custom_target(deploy
            COMMAND "${WINDEPLOYQT_EXECUTABLE}" --no-translations "$<TARGET_FILE:Gazer>"
            DEPENDS Gazer
        )
    else()
        message(WARNING "windeployqt not found — run it manually after build or Gazer may fail to start")
    endif()
endif()

install(TARGETS Gazer RUNTIME DESTINATION bin)
install(DIRECTORY resources/ DESTINATION bin/resources)

enable_testing()
set(GAZER_PAGE_TEST_LIB
    src/layout/PageDim.cpp
    src/layout/PageDimMesh.cpp
    src/layout/PageActionParse.cpp
    src/layout/PageActionParseFields.cpp
    src/layout/PageLoader.cpp
    src/layout/PageResolve.cpp
    src/layout/PageDetector.cpp
    src/layout/PageHit.cpp
    src/layout/KeyGravity.cpp
    src/layout/PageCompose.cpp
    src/layout/PageWriter.cpp
    src/layout/PageEdit.cpp
    src/layout/PageCatalog.cpp
    src/assist/AhkLauncher.cpp
    src/assist/ChildProcess.cpp
    src/assist/SidecarHost.cpp
    src/input/VirtualGamepad.cpp
    src/input/VigemLib.cpp
    src/input/VigemDiscovery.cpp
    src/input/VigemRelease.cpp
    src/input/InjectGate.cpp
    src/assist/ActionLoopService.cpp
    src/app/ActionSequence.cpp
    src/app/ActionChannel.cpp
    src/utils/AppDirs.cpp
    src/utils/CrashDump.cpp
    src/utils/Log.cpp
    src/utils/Heartbeat.cpp
    src/utils/WinProcess.cpp
)
add_executable(GazerPageTests
    tests/page_tests_main.cpp
    tests/PageLoaderTest.cpp
    tests/PageLoaderActionTest.cpp
    tests/PageDimTest.cpp
    tests/PageNavTest.cpp
    tests/PageHitTest.cpp
    tests/PageHitLiveTest.cpp
    tests/VolumeBoardTest.cpp
    src/assist/VolumeBoard.cpp
    src/ui/SliderTrack.cpp
    tests/PageComposeTest.cpp
    tests/SettingsLayoutTest.cpp
    tests/AppSettingsTest.cpp
    tests/MaterialPaletteTest.cpp
    tests/MouseDwellMoveTest.cpp
    tests/MouseLeftDragTest.cpp
    src/app/AppSettings.cpp
    src/assist/HarperLint.cpp
    src/app/AppSettingsIo.cpp
    src/app/AppSettingsTheme.cpp
    src/app/SettingsCatalog.cpp
    src/app/UpdateRelease.cpp
    src/assist/ElevenRequest.cpp
    src/assist/VoiceStyles.cpp
    src/ui/Theme.cpp
    src/ui/ThemeScheme.cpp
    src/ui/MaterialPalette.cpp
    src/ui/PickStyle.cpp
    tests/ProgressPaintTest.cpp
    tests/ScrollBarTest.cpp
    tests/PhraseCaretGazeTest.cpp
    tests/FileBrowserFaceTest.cpp
    src/ui/ScrollBar.cpp
    tests/ComboMouseTest.cpp
    tests/LookToScrollTest.cpp
    tests/AhkLauncherTest.cpp
    tests/SidecarHostTest.cpp
    tests/VirtualGamepadTest.cpp
    tests/InboundActionsTest.cpp
    tests/ActionChannelTest.cpp
    tests/HeartbeatTest.cpp
    tests/LogRotateTest.cpp
    tests/InjectGateTest.cpp
    tests/WinProcessTest.cpp
    tests/ActionLoopServiceTest.cpp
    tests/ActionSequenceTest.cpp
    src/app/InboundActions.cpp
    tests/KeyStateManagerTest.cpp
    tests/ColorPickerHexTest.cpp
    tests/HeadPoseMapperTest.cpp
    tests/KeyGravityTest.cpp
    tests/SettingsMigrationTest.cpp
    tests/SettingsInstallPolicyTest.cpp
    tests/SettingsCatalogTest.cpp
    tests/UpdateReleaseTest.cpp
    tests/TrackingWatchTest.cpp
    src/core/TrackingWatch.cpp
    src/core/TobiiPumpHealth.cpp
    # Q_OBJECT test seam. Not in GAZER_HEADERS: listing the header there makes
    # AUTOMOC emit FakeTracker into Gazer.exe without this source file.
    # ITracker.h must be a source of this target. AUTOMOC does not moc a
    # Q_OBJECT base that is only included through FakeTracker.h, so the
    # signal implementations (gazeUpdated, trackingLost, the vtable) are missing.
    src/core/ITracker.h
    src/core/FakeTracker.cpp
    src/assist/HeadPoseMapper.cpp
    # HeadPoseMapper calls MouseInjector. That TU includes WinOverlay.h (QWidget)
    # and constructs OverlayInputPassThrough, defined in WinOverlay.cpp.
    src/input/MouseInjector.cpp
    src/utils/WinOverlay.cpp
    src/mapping/HeadPoseCurve.cpp
    src/input/KeyStateManager.cpp
    src/input/KeyGlyphs.cpp
    ${GAZER_PAGE_TEST_LIB}
)
target_include_directories(GazerPageTests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_link_libraries(GazerPageTests PRIVATE Qt6::Core Qt6::Gui Qt6::Widgets Qt6::Network Qt6::Test
    gazer_core_ffi_cxx)
if(WIN32)
    # WinOverlay::processHasUiAccess calls OpenProcessToken / GetTokenInformation.
    target_link_libraries(GazerPageTests PRIVATE user32 shell32 advapi32)
endif()
target_compile_definitions(GazerPageTests PRIVATE
    "GAZER_TEST_FIXTURES=\"${CMAKE_SOURCE_DIR}/tests/fixtures\""
    "GAZER_SOURCE_DIR=\"${CMAKE_SOURCE_DIR}\""
)
add_test(NAME GazerPageTests COMMAND GazerPageTests)

add_executable(GazerDwellTests
    tests/DwellStateMachineTest.cpp
    src/layout/DwellStateMachine.cpp
)
target_include_directories(GazerDwellTests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_link_libraries(GazerDwellTests PRIVATE Qt6::Core Qt6::Gui Qt6::Test)
add_test(NAME GazerDwellTests COMMAND GazerDwellTests)

add_executable(GazerSpeechTests
    tests/speech_tests_main.cpp
    tests/ElevenRequestTest.cpp
    tests/VoiceStylesTest.cpp
    tests/ComposeBufferTest.cpp
    tests/VoiceCatalogTest.cpp
    tests/SoundboardStoreTest.cpp
    tests/SpeechHistoryTest.cpp
    tests/AudioGainTest.cpp
    tests/AudioOutputTest.cpp
    tests/SystemVolumeTest.cpp
    tests/SpeechStreamTest.cpp
    tests/PcmFxTest.cpp
    tests/HarperLintTest.cpp
    tests/ComposeAutoTypeTest.cpp
    tests/SharedGoldenTest.cpp
    src/assist/AudioOutput.cpp
    src/assist/SystemVolume.cpp
    src/assist/ElevenRequest.cpp
    src/assist/VoiceStyles.cpp
    src/assist/WsFrame.cpp
    src/assist/DialogueSocket.cpp
    src/assist/ComposeBuffer.cpp
    src/app/ComposeAutoType.cpp
    src/assist/HarperLint.cpp
    src/assist/HarperClient.cpp
    src/assist/VoiceCatalog.cpp
    src/assist/SoundboardStore.cpp
    src/assist/SoundboardAction.cpp
    src/assist/SoundboardWorkspace.cpp
    src/assist/SpeechHistory.cpp
    src/assist/Mp3File.cpp
    src/assist/ElevenClient.cpp
    src/assist/ElevenHttp.cpp
    src/assist/PcmFx.cpp
)
target_include_directories(GazerSpeechTests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_compile_definitions(GazerSpeechTests PRIVATE
    "GAZER_SOURCE_DIR=\"${CMAKE_SOURCE_DIR}\""
)
target_link_libraries(GazerSpeechTests PRIVATE Qt6::Core Qt6::Gui Qt6::Network Qt6::Multimedia Qt6::Test
    gazer_core_ffi_cxx)
if(WIN32)
    target_link_libraries(GazerSpeechTests PRIVATE ole32 uuid mfplat mfreadwrite mfuuid)
endif()
add_test(NAME GazerSpeechTests COMMAND GazerSpeechTests)

add_executable(GazerPredictTests
    tests/predict_tests_main.cpp
    tests/PredictTest.cpp
    tests/CharPriorTest.cpp
    src/predict/PredictModel.cpp
    src/predict/PredictBeam.cpp
    src/predict/PredictScore.cpp
    src/predict/PredictBlob.cpp
    src/predict/PredictNext.cpp
    src/predict/CharPrior.cpp
    src/predict/TypingContext.cpp
    src/predict/PredictTrain.cpp
)
target_include_directories(GazerPredictTests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_compile_definitions(GazerPredictTests PRIVATE
    "GAZER_SOURCE_DIR=\"${CMAKE_SOURCE_DIR}\""
)
target_link_libraries(GazerPredictTests PRIVATE Qt6::Core Qt6::Test)
add_test(NAME GazerPredictTests COMMAND GazerPredictTests)

# Qt sets CMAKE_WIN32_EXECUTABLE ON, so these become GUI programs with no
# console. QTest then writes into the void and ctest --output-on-failure
# records an empty log for both passes and failures.
if(WIN32)
    set_target_properties(GazerPageTests GazerDwellTests GazerSpeechTests GazerPredictTests
        PROPERTIES WIN32_EXECUTABLE FALSE)
endif()

if(WIN32)
    add_executable(GazerUpdate WIN32 src/update/GazerUpdate.cpp)
    target_include_directories(GazerUpdate PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
    target_link_libraries(GazerUpdate PRIVATE wintrust crypt32 shell32)
    # The helper copies itself to Temp so msiexec can replace Program Files.
    # libstdc++ and libgcc must be inside the exe. A Temp copy cannot see the
    # MinGW DLLs that ship beside the installed helper, and the loader then
    # exits STATUS_DLL_NOT_FOUND before install or relaunch.
    target_link_options(GazerUpdate PRIVATE -static -static-libgcc -static-libstdc++)
endif()

add_executable(BuildPredictModel
    tools/build-predict-model.cpp
    src/predict/PredictModel.cpp
    src/predict/PredictBeam.cpp
    src/predict/PredictScore.cpp
    src/predict/PredictBlob.cpp
    src/predict/CharPrior.cpp
    src/predict/PredictTrain.cpp
)
target_include_directories(BuildPredictModel PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_link_libraries(BuildPredictModel PRIVATE Qt6::Core)
