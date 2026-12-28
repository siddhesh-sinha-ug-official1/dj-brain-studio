#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include <cstdio>
#include <cstring>

#include "flutter_window.h"
#include "utils.h"

namespace {
LONG WINAPI DjBrainUnhandledExceptionFilter(EXCEPTION_POINTERS* ep) noexcept {
  if (HMODULE eng = ::GetModuleHandleW(L"dj_brain_engine.dll")) {
    using ShutdownFn = int(__cdecl*)();
    auto fn = reinterpret_cast<ShutdownFn>(
        ::GetProcAddress(eng, "djbrain_emergency_shutdown"));
    if (fn != nullptr) {
      fn();
    }
  }

  wchar_t local_app[MAX_PATH]{};
  DWORD n = ::GetEnvironmentVariableW(L"LOCALAPPDATA", local_app, MAX_PATH);
  if (n > 0 && n < MAX_PATH - 44) {
    wchar_t dir_path[MAX_PATH]{};
    wchar_t file_path[MAX_PATH]{};
    ::_snwprintf_s(dir_path, MAX_PATH, _TRUNCATE, L"%ls\\DJBrainStudio",
                   local_app);
    ::CreateDirectoryW(dir_path, nullptr);
    ::_snwprintf_s(file_path, MAX_PATH, _TRUNCATE,
                   L"%ls\\DJBrainStudio\\last_crash.log", local_app);

    WIN32_FILE_ATTRIBUTE_DATA fad{};
    bool truncate_log =
        ::GetFileAttributesExW(file_path, GetFileExInfoStandard, &fad) != 0 &&
        (fad.nFileSizeHigh > 0 || fad.nFileSizeLow > 32768);
    HANDLE hf = ::CreateFileW(
        file_path, truncate_log ? GENERIC_WRITE : FILE_APPEND_DATA,
        FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
        truncate_log ? CREATE_ALWAYS : OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL,
        nullptr);
    if (hf != INVALID_HANDLE_VALUE) {
      DWORD exc_code =
          (ep && ep->ExceptionRecord) ? ep->ExceptionRecord->ExceptionCode : 0;
      void* exc_addr = (ep && ep->ExceptionRecord)
                           ? ep->ExceptionRecord->ExceptionAddress
                           : nullptr;
      char mod_base[128] = "unknown";
      ULONG_PTR rva = 0;
      HMODULE fault_mod = nullptr;
      if (exc_addr != nullptr &&
          ::GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                   GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                               reinterpret_cast<LPCSTR>(exc_addr),
                               &fault_mod)) {
        char full_mod[MAX_PATH]{};
        if (::GetModuleFileNameA(fault_mod, full_mod, MAX_PATH) > 0) {
          const char* slash = std::strrchr(full_mod, '\\');
          const char* base = slash ? (slash + 1) : full_mod;
          ::strncpy_s(mod_base, sizeof(mod_base), base, _TRUNCATE);
        }
        rva = reinterpret_cast<ULONG_PTR>(exc_addr) -
              reinterpret_cast<ULONG_PTR>(fault_mod);
      }
      SYSTEMTIME st{};
      ::GetSystemTime(&st);
      char line[320]{};
      int len = std::snprintf(
          line, sizeof(line),
          "[%04u-%02u-%02uT%02u:%02u:%02uZ] [win32-seh] code=0x%08lX "
          "module=%s+0x%llX\r\n",
          st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond,
          exc_code, mod_base, static_cast<unsigned long long>(rva));
      if (len > 0) {
        DWORD to_write = static_cast<DWORD>(
            (static_cast<size_t>(len) < sizeof(line)) ? len
                                                      : (sizeof(line) - 1));
        DWORD written = 0;
        ::WriteFile(hf, line, to_write, &written, nullptr);
      }
      ::CloseHandle(hf);
    }
  }
  return EXCEPTION_CONTINUE_SEARCH;
}
}  // namespace

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t* command_line, _In_ int show_command) {
  ::SetUnhandledExceptionFilter(DjBrainUnhandledExceptionFilter);
  HANDLE single_instance_mutex =
      ::CreateMutexW(nullptr, TRUE, L"Local\\DJBrainStudio_SingleInstance_v1");
  DWORD mutex_err = ::GetLastError();
  bool already_running =
      (single_instance_mutex != nullptr && mutex_err == ERROR_ALREADY_EXISTS) ||
      (single_instance_mutex == nullptr && mutex_err == ERROR_ACCESS_DENIED);
  if (already_running) {
    const UINT show_msg = FlutterWindow::GetSingleInstanceShowMessage();
    if (show_msg != 0) {
      HWND existing = nullptr;
      for (int attempt = 0; attempt < 5; ++attempt) {
        existing = ::FindWindowW(L"FLUTTER_RUNNER_WIN32_WINDOW",
                                 L"DJ Brain Studio");
        if (existing != nullptr) {
          break;
        }
        ::Sleep(50);
      }
      if (existing != nullptr) {
        DWORD owner_pid = 0;
        ::GetWindowThreadProcessId(existing, &owner_pid);
        if (owner_pid != 0) {
          ::AllowSetForegroundWindow(owner_pid);
        }
        DWORD_PTR res = 0;
        ::SendMessageTimeoutW(existing, show_msg, 0, 0, SMTO_ABORTIFHUNG, 1000,
                              &res);
      }
    }
    if (single_instance_mutex != nullptr) {
      ::CloseHandle(single_instance_mutex);
    }
    return EXIT_SUCCESS;
  }

  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  HRESULT com_hr = ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  flutter::DartProject project(L"data");
  project.set_dart_entrypoint_arguments(GetCommandLineArguments());

  FlutterWindow window(project);
  Win32Window::Point origin(60, 60);
  Win32Window::Size size(1400, 860);
  if (!window.Create(L"DJ Brain Studio", origin, size)) {
    if (SUCCEEDED(com_hr)) {
      ::CoUninitialize();
    }
    if (single_instance_mutex != nullptr) {
      ::ReleaseMutex(single_instance_mutex);
      ::CloseHandle(single_instance_mutex);
    }
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0) > 0) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  window.Destroy();
  if (SUCCEEDED(com_hr)) {
    ::CoUninitialize();
  }
  if (single_instance_mutex != nullptr) {
    ::ReleaseMutex(single_instance_mutex);
    ::CloseHandle(single_instance_mutex);
  }
  return EXIT_SUCCESS;
}
