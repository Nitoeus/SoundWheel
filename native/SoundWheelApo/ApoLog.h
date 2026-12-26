// Tiny diagnostic log for the APO: %ProgramData%\SoundWheel\apo.log.
// Only used from non-real-time callbacks (load, format negotiation, lock/unlock).
// The installer creates the folder with write access for LocalService (audiodg.exe).
#pragma once

#include <windows.h>
#include <cstdarg>
#include <cstdio>
#include <cwchar>

namespace soundwheel {

inline void ApoLog(const wchar_t* format, ...)
{
    static SRWLOCK lock = SRWLOCK_INIT;
    constexpr LONGLONG kMaxBytes = 512 * 1024;

    wchar_t message[600];
    va_list args;
    va_start(args, format);
    _vsnwprintf_s(message, _TRUNCATE, format, args);
    va_end(args);

    SYSTEMTIME t;
    GetLocalTime(&t);
    char line[2000];
    char utf8[1800]; // three bytes for each character at most
    if (WideCharToMultiByte(CP_UTF8, 0, message, -1, utf8, sizeof(utf8), nullptr, nullptr) == 0)
        return;
    const int length = sprintf_s(line, "%04u-%02u-%02u %02u:%02u:%02u.%03u [pid %lu] %s\r\n",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds,
        GetCurrentProcessId(), utf8);

    OutputDebugStringA(line);

    wchar_t path[MAX_PATH];
    const DWORD n = GetEnvironmentVariableW(L"ProgramData", path, MAX_PATH);
    if (n == 0 || n > MAX_PATH - 40)
        wcscpy_s(path, L"C:\\ProgramData");
    wcscat_s(path, L"\\SoundWheel\\apo.log");

    AcquireSRWLockExclusive(&lock);
    HANDLE file = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                              OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file != INVALID_HANDLE_VALUE)
    {
        LARGE_INTEGER size{};
        if (GetFileSizeEx(file, &size) && size.QuadPart > kMaxBytes)
        {
            // Start over instead of growing forever.
            CloseHandle(file);
            file = CreateFileW(path, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                               CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        }
        if (file != INVALID_HANDLE_VALUE)
        {
            DWORD written = 0;
            WriteFile(file, line, static_cast<DWORD>(length), &written, nullptr);
            CloseHandle(file);
        }
    }
    ReleaseSRWLockExclusive(&lock);
}

} // namespace soundwheel
