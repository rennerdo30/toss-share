#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <flutter_windows.h>
#include <io.h>
#include <stdio.h>
#include <windows.h>

#include <iostream>

#include "flutter_window.h"
#include "single_instance.h"
#include "utils.h"

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Two instances would sync the same data at the same time.
  if (!ClaimSingleInstance()) {
    return EXIT_SUCCESS;
  }

  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  bool hasConsole = ::AttachConsole(ATTACH_PARENT_PROCESS);
  if (!hasConsole && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
    hasConsole = true;
  }

  // Redirect stdout/stderr to the attached console so Rust logs are visible
  if (hasConsole) {
    FILE* unused;
    if (freopen_s(&unused, "CONOUT$", "w", stdout) == 0) {
      setvbuf(stdout, nullptr, _IONBF, 0);
    }
    if (freopen_s(&unused, "CONOUT$", "w", stderr) == 0) {
      setvbuf(stderr, nullptr, _IONBF, 0);
    }
    std::ios::sync_with_stdio();
    FlutterDesktopResyncOutputStreams();
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(900, 640);
  if (!window.Create(L"Toss", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
