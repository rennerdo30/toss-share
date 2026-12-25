#include "single_instance.h"

namespace {

constexpr wchar_t kMutexName[] = L"Local\\dev.renner.toss";
constexpr wchar_t kShowMessageName[] = L"dev.renner.toss.show";

}  // namespace

UINT ShowInstanceMessage() {
  static const UINT message = ::RegisterWindowMessageW(kShowMessageName);
  return message;
}

bool ClaimSingleInstance() {
  // Held until the process ends, also when it crashes.
  const HANDLE mutex = ::CreateMutexW(nullptr, FALSE, kMutexName);
  const DWORD error = ::GetLastError();
  // Without the mutex, running twice is better than not running at all.
  if (mutex != nullptr && error != ERROR_ALREADY_EXISTS) {
    return true;
  }
  if (mutex == nullptr && error != ERROR_ACCESS_DENIED) {
    return true;
  }
  // Only the process the user just started may pass on the foreground.
  ::AllowSetForegroundWindow(ASFW_ANY);
  ::PostMessageW(HWND_BROADCAST, ShowInstanceMessage(), 0, 0);
  if (mutex != nullptr) {
    ::CloseHandle(mutex);
  }
  return false;
}
