// drive.c: runs a program once for each line of a file, with that line as the program's whole command line
// (CreateProcessW, lpApplicationName = the program, lpCommandLine = the line), and prints what the program
// prints. Usage: drive PROGRAM.exe CASES.txt > out.txt
// A line is UTF-8. `<<XXXX>>` stands for the one UTF-16 unit XXXX (hex), so a lone surrogate can be written.
// A line `@empty` gives an empty command line, a line `@null` gives a null one. A line that starts with `#` is skipped.
// The first line of output for a case is `### N: ` and the line, so that two outputs can be compared with diff.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

static wchar_t *widen(const char *line) {
    int n = MultiByteToWideChar(CP_UTF8, 0, line, -1, NULL, 0);
    wchar_t *plain = malloc(n * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, 0, line, -1, plain, n);
    wchar_t *out = malloc((n + 1) * sizeof(wchar_t));
    size_t o = 0;
    for (size_t i = 0; plain[i];) {
        if (plain[i] == L'<' && plain[i + 1] == L'<' && wcschr(plain + i + 2, L'>') && wcsncmp(wcschr(plain + i + 2, L'>'), L">>", 2) == 0) {
            wchar_t *close = wcschr(plain + i + 2, L'>');
            out[o++] = (wchar_t)wcstoul(plain + i + 2, NULL, 16);
            i = (close - plain) + 2;
        } else {
            out[o++] = plain[i++];
        }
    }
    out[o] = 0;
    free(plain);
    return out;
}

int wmain(int argc, wchar_t **argv) {
    if (argc != 3) { fprintf(stderr, "usage: drive PROGRAM CASES\n"); return 2; }
    FILE *cases = _wfopen(argv[2], L"rb");
    if (!cases) { fprintf(stderr, "no cases file\n"); return 2; }
    char line[4096];
    int number = 0;
    while (fgets(line, sizeof line, cases)) {
        size_t n = strlen(line);
        while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
        if (line[0] == '#') continue;
        number++;
        printf("### %d: %s\n", number, line);
        fflush(stdout);
        SECURITY_ATTRIBUTES sa = { sizeof sa, NULL, TRUE };
        HANDLE read, write;
        CreatePipe(&read, &write, &sa, 0);
        SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);
        STARTUPINFOW si = { sizeof si };
        si.dwFlags = STARTF_USESTDHANDLES;
        si.hStdOutput = write; si.hStdError = write; si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        PROCESS_INFORMATION pi;
        wchar_t *command = NULL;
        if (strcmp(line, "@null") == 0) command = NULL;
        else if (strcmp(line, "@empty") == 0) { command = malloc(2 * sizeof(wchar_t)); command[0] = 0; }
        else command = widen(line);
        BOOL ok = CreateProcessW(argv[1], command, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi);
        CloseHandle(write);
        if (!ok) { printf("CreateProcess failed: %lu\n", GetLastError()); CloseHandle(read); continue; }
        char buffer[4096]; DWORD got;
        while (ReadFile(read, buffer, sizeof buffer, &got, NULL) && got) fwrite(buffer, 1, got, stdout);
        WaitForSingleObject(pi.hProcess, INFINITE);
        DWORD code = 0; GetExitCodeProcess(pi.hProcess, &code);
        if (code) printf("exit=%lu\n", code);
        CloseHandle(pi.hProcess); CloseHandle(pi.hThread); CloseHandle(read);
    }
    return 0;
}
