#define _UNICODE
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <tlhelp32.h>
#include <wchar.h>

// Match the installed executable in the setup session. Keep the same process
// handle for identity checks and termination so PID reuse cannot redirect it.
static int running(const wchar_t *path, BOOL force) {
    DWORD session;
    if (!ProcessIdToSessionId(GetCurrentProcessId(), &session)) return 2;
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return 2;
    PROCESSENTRY32W entry = {0};
    entry.dwSize = sizeof(entry);
    BOOL more = Process32FirstW(snapshot, &entry);
    int status = more ? 0 : 2;
    for (; more; more = Process32NextW(snapshot, &entry)) {
        DWORD other;
        if (_wcsicmp(entry.szExeFile, L"MicMash.exe") ||
            !ProcessIdToSessionId(entry.th32ProcessID, &other) || other != session) continue;
        HANDLE proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE |
            (force ? PROCESS_TERMINATE : 0), FALSE, entry.th32ProcessID);
        if (!proc) { status = 2; continue; }
        wchar_t file[32768];
        DWORD size = sizeof(file)/sizeof(*file);
        if (!QueryFullProcessImageNameW(proc, 0, file, &size)) status = 2;
        else if (!_wcsicmp(file, path) && WaitForSingleObject(proc,0)==WAIT_TIMEOUT) {
            if (!force) status = 1;
            else if (!TerminateProcess(proc, 1) || WaitForSingleObject(proc,3000)!=WAIT_OBJECT_0) status = 2;
        }
        CloseHandle(proc);
    }
    CloseHandle(snapshot);
    return status;
}
int wmain(int argc, wchar_t **argv) {
    if (argc != 3) return 2;
    if (!wcscmp(argv[1],L"check")) return running(argv[2],FALSE);
    if (!wcscmp(argv[1],L"end")) return running(argv[2],TRUE);
    if (wcscmp(argv[1],L"quit") || running(argv[2],FALSE)!=1) return 2;
    HANDLE event = OpenEventW(EVENT_MODIFY_STATE,FALSE,L"Local\\MicMash.Setup.Quit.v1");
    if (!event) return 1;
    SetEvent(event);
    CloseHandle(event);
    for(int i=0;i<50;i++){
        Sleep(100);
        if (!running(argv[2],FALSE)) return 0;
    }
    return 1;
}
