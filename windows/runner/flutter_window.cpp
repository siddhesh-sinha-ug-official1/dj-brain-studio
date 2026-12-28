#include "flutter_window.h"

#include <commctrl.h>
#include <dwmapi.h>
#include <flutter_windows.h>
#include <shellapi.h>
#include <windows.h>

#include <cwchar>
#include <optional>

#include "flutter/generated_plugin_registrant.h"

namespace {
constexpr UINT_PTR kA11yShieldSubclassId = 0x444A4231;  // 'DJB1'
constexpr int kMinLogicalWidth = 1024;
constexpr int kMinLogicalHeight = 680;
constexpr DWORD kDwmwaUseImmersiveDarkMode = 20;

void EmergencyShutdownDjBrainNativeEngine() noexcept {
  HMODULE mod = ::GetModuleHandleW(L"dj_brain_engine.dll");
  if (mod == nullptr) {
    return;
  }
  using ShutdownFn = int(__cdecl*)();
  auto fn = reinterpret_cast<ShutdownFn>(
      ::GetProcAddress(mod, "djbrain_emergency_shutdown"));
  if (fn != nullptr) {
    fn();
  }
}

bool HasEnableAccessibilityFlag() noexcept {
  const wchar_t* cmd = ::GetCommandLineW();
  if (cmd == nullptr) {
    return false;
  }
  int argc = 0;
  wchar_t** argv = ::CommandLineToArgvW(cmd, &argc);
  if (argv == nullptr) {
    return false;
  }
  bool enabled = false;
  for (int i = 1; i < argc; ++i) {
    if (::wcscmp(argv[i], L"--enable-accessibility") == 0) {
      enabled = true;
      break;
    }
  }
  ::LocalFree(argv);
  return enabled;
}

// Guards child FLUTTERVIEW HWND against Flutter 3.50.1 Windows accessibility_bridge.cc
// null AXNode probes when --enable-accessibility is not requested.
LRESULT CALLBACK FlutterViewA11yShieldProc(HWND hwnd, UINT msg, WPARAM wparam,
                                           LPARAM lparam,
                                           UINT_PTR subclass_id,
                                           DWORD_PTR /*ref_data*/) noexcept {
  if (msg == WM_GETOBJECT) {
    return 0;
  }
  if (msg == WM_NCDESTROY) {
    ::RemoveWindowSubclass(hwnd, FlutterViewA11yShieldProc, subclass_id);
  }
  return ::DefSubclassProc(hwnd, msg, wparam, lparam);
}
}  // namespace

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {
  Destroy();
}

// static
UINT FlutterWindow::GetSingleInstanceShowMessage() noexcept {
  static const UINT kMsg =
      ::RegisterWindowMessageW(L"DJBrainStudio_ShowWindow_v1");
  return kMsg;
}

void FlutterWindow::RemoveA11yShield() noexcept {
  if (a11y_shield_installed_ && flutter_view_hwnd_ != nullptr) {
    if (::IsWindow(flutter_view_hwnd_)) {
      ::RemoveWindowSubclass(flutter_view_hwnd_, FlutterViewA11yShieldProc,
                             kA11yShieldSubclassId);
    }
    a11y_shield_installed_ = false;
  }
  flutter_view_hwnd_ = nullptr;
}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  HWND top_hwnd = GetHandle();
  if (top_hwnd != nullptr) {
    BOOL dark_mode = TRUE;
    ::DwmSetWindowAttribute(top_hwnd, kDwmwaUseImmersiveDarkMode, &dark_mode,
                            sizeof(dark_mode));
    show_message_id_ = GetSingleInstanceShowMessage();
    if (show_message_id_ != 0) {
      CHANGEFILTERSTRUCT cfs{};
      cfs.cbSize = sizeof(cfs);
      ::ChangeWindowMessageFilterEx(top_hwnd, show_message_id_, MSGFLT_ALLOW,
                                    &cfs);
    }
  }

  RECT frame = GetClientArea();
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());

  flutter_view_hwnd_ = flutter_controller_->view()->GetNativeWindow();
  if (flutter_view_hwnd_ != nullptr && !HasEnableAccessibilityFlag()) {
    a11y_shield_installed_ =
        ::SetWindowSubclass(flutter_view_hwnd_, FlutterViewA11yShieldProc,
                            kA11yShieldSubclassId, 0) == TRUE;
  }

  SetChildContent(flutter_view_hwnd_);
  flutter_controller_->engine()->SetNextFrameCallback([&]() { this->Show(); });
  flutter_controller_->ForceRedraw();
  return true;
}

void FlutterWindow::OnDestroy() {
  RemoveA11yShield();
  EmergencyShutdownDjBrainNativeEngine();
  if (flutter_controller_) {
    flutter_controller_.reset();
  }
  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  if (show_message_id_ != 0 && message == show_message_id_) {
    if (::IsIconic(hwnd)) {
      ::ShowWindow(hwnd, SW_RESTORE);
    } else {
      ::ShowWindow(hwnd, SW_SHOW);
    }
    ::SetForegroundWindow(hwnd);
    return 0;
  }

  if (message == WM_GETMINMAXINFO && lparam != 0) {
    auto* mmi = reinterpret_cast<MINMAXINFO*>(lparam);
    HMONITOR mon = ::MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    UINT dpi = FlutterDesktopGetDpiForMonitor(mon);
    if (dpi == 0) {
      dpi = 96;
    }
    const double scale = static_cast<double>(dpi) / 96.0;
    mmi->ptMinTrackSize.x = static_cast<LONG>(kMinLogicalWidth * scale);
    mmi->ptMinTrackSize.y = static_cast<LONG>(kMinLogicalHeight * scale);
    return 0;
  }

  if (message == WM_QUERYENDSESSION) {
    return TRUE;
  }

  if (message == WM_ENDSESSION && wparam == TRUE) {
    EmergencyShutdownDjBrainNativeEngine();
    RemoveA11yShield();
    flutter_controller_.reset();
    ::PostQuitMessage(0);
    return 0;
  }

  if (flutter_controller_ &&
      !(a11y_shield_installed_ && message == WM_GETOBJECT)) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  if (message == WM_FONTCHANGE && flutter_controller_ &&
      flutter_controller_->engine()) {
    flutter_controller_->engine()->ReloadSystemFonts();
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
