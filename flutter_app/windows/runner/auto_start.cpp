#include "auto_start.h"

#include <string>

namespace {

constexpr wchar_t kRunKey[] =
    L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";
constexpr wchar_t kValueName[] = L"Toss";
// The longest path Windows supports, including the terminator.
constexpr DWORD kMaxPathLength = 32768;

// The quoted path of this executable, or an empty string if it is unknown.
std::wstring StartCommand() {
  std::wstring path(kMaxPathLength, L'\0');
  const DWORD length =
      ::GetModuleFileNameW(nullptr, path.data(), kMaxPathLength);
  if (length == 0 || length >= kMaxPathLength) {
    return std::wstring();
  }
  path.resize(length);
  return L"\"" + path + L"\"";
}

}  // namespace

LSTATUS SetAutoStart(bool enabled) {
  if (!enabled) {
    const LSTATUS status =
        ::RegDeleteKeyValueW(HKEY_CURRENT_USER, kRunKey, kValueName);
    return status == ERROR_FILE_NOT_FOUND ? ERROR_SUCCESS : status;
  }
  const std::wstring command = StartCommand();
  if (command.empty()) {
    return ERROR_BAD_PATHNAME;
  }
  const DWORD bytes =
      static_cast<DWORD>((command.size() + 1) * sizeof(wchar_t));
  return ::RegSetKeyValueW(HKEY_CURRENT_USER, kRunKey, kValueName, REG_SZ,
                           command.c_str(), bytes);
}

bool IsAutoStartEnabled() {
  const std::wstring command = StartCommand();
  if (command.empty()) {
    return false;
  }
  std::wstring saved(kMaxPathLength, L'\0');
  DWORD bytes = static_cast<DWORD>(saved.size() * sizeof(wchar_t));
  const LSTATUS status =
      ::RegGetValueW(HKEY_CURRENT_USER, kRunKey, kValueName, RRF_RT_REG_SZ,
                     nullptr, saved.data(), &bytes);
  return status == ERROR_SUCCESS &&
         ::CompareStringOrdinal(saved.c_str(), -1, command.c_str(), -1,
                                TRUE) == CSTR_EQUAL;
}
