// Tests of win_io. Run as: test_io.exe <an empty directory to work in>
// Build: cl /std:c++17 /EHsc /MT /utf-8 /W4 test_io.cpp win_io.cpp

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <set>
#include <string>
#include <thread>
#include <vector>

extern "C" int64_t win_io(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e,
                          uint64_t f) noexcept;

static std::atomic<int> failures{0};
static std::atomic<int> checks{0};

static void check(int64_t got, int64_t want, const char* what, int line) {
    checks++;
    if (got != want) {
        failures++;
        printf("FAIL line %d: %s = %lld, expected %lld (GetLastError %lu)\n", line, what,
               static_cast<long long>(got), static_cast<long long>(want), GetLastError());
        fflush(stdout);
    }
}
#define EQ(got, want) check(static_cast<int64_t>(got), static_cast<int64_t>(want), #got, __LINE__)
#define TRUE_(it) EQ(!!(it), 1)

static uint64_t word(const char* p) { return reinterpret_cast<uint64_t>(p); }
static uint64_t word(const void* p) { return reinterpret_cast<uint64_t>(p); }
static uint64_t word(int64_t v) { return static_cast<uint64_t>(v); }
static uint64_t word(std::nullptr_t) { return 0; }
static uint64_t word(int v) { return static_cast<uint64_t>(static_cast<int64_t>(v)); }
static uint64_t word(unsigned v) { return v; }
static uint64_t word(uint64_t v) { return v; }

template <class... A> static int64_t sys(uint64_t number, A... args) {
    uint64_t all[6] = {word(args)...};
    return win_io(number, all[0], all[1], all[2], all[3], all[4], all[5]);
}

enum {
    READ = 0, WRITE = 1, OPEN = 2, CLOSE = 3, STAT = 4, FSTAT = 5, LSTAT = 6, LSEEK = 8, IOCTL = 16,
    PREAD = 17, PWRITE = 18, READV = 19, WRITEV = 20, ACCESS = 21, DUP = 32, DUP2 = 33, FCNTL = 72,
    FLOCK = 73, FSYNC = 74, FDATASYNC = 75, TRUNCATE = 76, FTRUNCATE = 77, GETCWD = 79, CHDIR = 80,
    RENAME = 82, MKDIR = 83, RMDIR = 84, UNLINK = 87, SYMLINK = 88, READLINK = 89, CHMOD = 90,
    FCHMOD = 91, GETDENTS64 = 217, OPENAT = 257, MKDIRAT = 258, NEWFSTATAT = 262, UNLINKAT = 263,
    LINKAT = 265, UTIMENSAT = 280, PIPE2 = 293, PREADV = 295, PWRITEV = 296, RENAMEAT2 = 316,
    PREADV2 = 327, PWRITEV2 = 328, STATX = 332,
};

constexpr unsigned RDONLY = 0, WRONLY = 01, RDWR = 02, CREAT = 0100, EXCL = 0200, TRUNC = 01000,
    APPEND = 02000, DIRECTORY = 0200000, NOFOLLOW = 0400000, CLOEXEC = 02000000;
constexpr unsigned FDCWD = 0xffffff9c;

struct Stat {
    uint64_t dev, ino, nlink;
    uint32_t mode, uid, gid, pad;
    uint64_t rdev;
    int64_t size, blksize, blocks, atime, atime_ns, mtime, mtime_ns, ctime, ctime_ns, reserved[3];
};

struct IoVec {
    const void* base;
    size_t len;
};

static int64_t open_(const std::string& path, unsigned flags, unsigned mode = 0666) {
    return sys(OPENAT, FDCWD, path.c_str(), flags, mode, path.size() + 1);
}

static std::string contents(const std::string& path) {
    int64_t fd = open_(path, RDONLY);
    if (fd < 0) return "<error " + std::to_string(fd) + ">";
    std::string out;
    char buffer[4096];
    for (;;) {
        int64_t n = sys(READ, fd, buffer, sizeof buffer);
        if (n <= 0) break;
        out.append(buffer, static_cast<size_t>(n));
    }
    EQ(sys(CLOSE, fd), 0);
    return out;
}

static void create(const std::string& path, const std::string& text) {
    int64_t fd = open_(path, WRONLY | CREAT | TRUNC);
    TRUE_(fd >= 3);
    EQ(sys(WRITE, fd, text.data(), text.size()), text.size());
    EQ(sys(CLOSE, fd), 0);
}

struct Listed {
    std::string name;
    uint8_t type;
    uint64_t ino;
};

static std::vector<Listed> list(int64_t fd, unsigned room) {
    std::vector<Listed> out;
    std::vector<unsigned char> buffer(room);
    for (;;) {
        int64_t n = sys(GETDENTS64, fd, buffer.data(), room);
        TRUE_(n >= 0);
        if (n <= 0) return out;
        for (int64_t at = 0; at < n;) {
            uint16_t size;
            uint64_t ino;
            memcpy(&ino, &buffer[at], 8);
            memcpy(&size, &buffer[at + 16], 2);
            TRUE_(size % 8 == 0 && size > 19);
            out.push_back({reinterpret_cast<char*>(&buffer[at + 19]), buffer[at + 18], ino});
            at += size;
        }
    }
}

// ---- The child, whose standard handles the parent chooses

static int child(const char* what) {
    if (!strcmp(what, "echo")) {
        char buffer[1024];
        for (;;) {
            int64_t n = sys(READ, 0, buffer, sizeof buffer);
            if (n < 0) return 2;
            if (n == 0) break;
            if (sys(WRITE, 1, buffer, n) != n) return 3;
        }
        const char* note = "кінець";
        IoVec parts[2] = {{note, strlen(note)}, {"\n", 1}};
        if (sys(WRITEV, 2, parts, 2) != static_cast<int64_t>(strlen(note)) + 1) return 4;
        return 0;
    }
    if (!strcmp(what, "report")) { // as _report does
        IoVec part = {"паніка", strlen("паніка")};
        return sys(PWRITEV2, 2, &part, 1, -1, 0, 0) == static_cast<int64_t>(part.len) ? 0 : 5;
    }
    if (!strcmp(what, "broken")) {
        // The parent has closed the reading end.
        for (int i = 0; i < 100; i++) {
            int64_t n = sys(WRITE, 1, "x", 1);
            if (n == -32) return 0;
            Sleep(10);
        }
        return 6;
    }
    if (!strcmp(what, "redirected")) { // stdout is a file
        if (sys(WRITE, 1, "abcdef", 6) != 6) return 7;
        if (sys(PWRITE, 1, "XY", 2, 1) != 2) return 8;
        if (sys(LSEEK, 1, 0, 1) != 6) return 9;
        if (sys(WRITE, 1, "!", 1) != 1) return 10;
        Stat s{};
        if (sys(FSTAT, 1, &s) != 0 || s.size != 7 || (s.mode & 0170000) != 0100000) return 11;
        if (sys(READ, 0, &s, 1) != 0) return 12; // stdin is NUL
        if (sys(IOCTL, 1, 0x5401, &s) != -25) return 13;
        return 0;
    }
    if (!strcmp(what, "console")) { // a console of its own, which has no window
        const char* text = "Привіт 😀!";
        for (const char* byte = text; *byte; byte++) // characters come in pieces
            if (sys(WRITE, 1, byte, 1) != 1) return 20;
        wchar_t shown[16] = {};
        DWORD count = 0;
        const wchar_t* expected = L"Привіт ";
        if (!ReadConsoleOutputCharacterW(GetStdHandle(STD_OUTPUT_HANDLE), shown, 7, {0, 0}, &count) ||
            wcsncmp(shown, expected, 7))
            return 21;
        Stat s{};
        uint16_t size[4] = {};
        unsigned char settings[36];
        if (sys(IOCTL, 1, 0x5401, settings) != 0 || sys(IOCTL, 1, 0x5413, size) != 0 || !size[1]) return 22;
        if (sys(LSEEK, 1, 0, 1) != -29 || sys(FSTAT, 1, &s) != 0 || s.mode != 020666) return 23;

        INPUT_RECORD keys[5] = {};
        const wchar_t typed[5] = {L'ї', L'ж', L'\r', 0x1a, L'\r'};
        for (int i = 0; i < 5; i++) {
            keys[i].EventType = KEY_EVENT;
            keys[i].Event.KeyEvent.bKeyDown = TRUE;
            keys[i].Event.KeyEvent.wRepeatCount = 1;
            keys[i].Event.KeyEvent.uChar.UnicodeChar = typed[i];
            keys[i].Event.KeyEvent.wVirtualKeyCode = typed[i] == L'\r' ? VK_RETURN : 0;
        }
        if (!WriteConsoleInputW(GetStdHandle(STD_INPUT_HANDLE), keys, 5, &count)) return 24;
        std::string line;
        char c;
        while (line.size() < 16 && sys(READ, 0, &c, 1) == 1 && (line += c, c != '\n')) {}
        if (line != "їж\n") return 25;
        return sys(READ, 0, &c, 1) == 0 ? 0 : 26; // Ctrl+Z ends the input
    }
    if (!strcmp(what, "closed")) { // no standard handles at all
        return sys(WRITE, 1, "x", 1) == -9 && sys(READ, 0, &failures, 1) == -9 ? 0 : 14;
    }
    return 99;
}

struct Run {
    DWORD code = 1000;
    std::string out, err;
};

static Run run(const char* what, const std::string& input, const wchar_t* output_file, bool break_output,
               bool nothing) {
    Run result;
    SECURITY_ATTRIBUTES inherit{sizeof inherit, nullptr, TRUE};
    HANDLE in_read, in_write, out_read, out_write, err_read, err_write;
    CreatePipe(&in_read, &in_write, &inherit, 1 << 20);
    CreatePipe(&out_read, &out_write, &inherit, 1 << 20);
    CreatePipe(&err_read, &err_write, &inherit, 1 << 20);
    SetHandleInformation(in_write, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(err_read, HANDLE_FLAG_INHERIT, 0);

    HANDLE file = INVALID_HANDLE_VALUE, null = INVALID_HANDLE_VALUE;
    STARTUPINFOW start{};
    start.cb = sizeof start;
    start.dwFlags = STARTF_USESTDHANDLES;
    start.hStdInput = in_read;
    start.hStdOutput = out_write;
    start.hStdError = err_write;
    if (output_file) {
        file = CreateFileW(output_file, GENERIC_WRITE, FILE_SHARE_READ, &inherit, CREATE_ALWAYS, 0, nullptr);
        null = CreateFileW(L"NUL", GENERIC_READ, FILE_SHARE_READ, &inherit, OPEN_EXISTING, 0, nullptr);
        start.hStdOutput = file;
        start.hStdInput = null;
    }
    if (nothing) start.hStdInput = start.hStdOutput = start.hStdError = nullptr;
    if (break_output) CloseHandle(out_read);

    wchar_t self[32768];
    GetModuleFileNameW(nullptr, self, 32768);
    std::wstring command = L"\"" + std::wstring(self) + L"\" --child " + std::wstring(what, what + strlen(what));
    PROCESS_INFORMATION process{};
    BOOL started = CreateProcessW(self, &command[0], nullptr, nullptr, TRUE, 0, nullptr, nullptr, &start, &process);
    CloseHandle(in_read);
    CloseHandle(out_write);
    CloseHandle(err_write);
    if (started) {
        DWORD count;
        if (!input.empty()) WriteFile(in_write, input.data(), static_cast<DWORD>(input.size()), &count, nullptr);
        CloseHandle(in_write);
        WaitForSingleObject(process.hProcess, 20000);
        GetExitCodeProcess(process.hProcess, &result.code);
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
        char buffer[4096];
        if (!break_output)
            while (ReadFile(out_read, buffer, sizeof buffer, &count, nullptr) && count)
                result.out.append(buffer, count);
        while (ReadFile(err_read, buffer, sizeof buffer, &count, nullptr) && count)
            result.err.append(buffer, count);
    } else {
        CloseHandle(in_write);
    }
    if (!break_output) CloseHandle(out_read);
    CloseHandle(err_read);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
    if (null != INVALID_HANDLE_VALUE) CloseHandle(null);
    return result;
}

// ---- The tests

static void test_files() {
    EQ(open_("немає", RDONLY), -2);
    EQ(open_("немає/теж", WRONLY | CREAT), -2);
    EQ(open_("", RDONLY), -2);

    const std::string name = "файл Ї 😀.txt";
    int64_t fd = open_(name, RDWR | CREAT | EXCL | CLOEXEC);
    EQ(fd, 3);
    EQ(open_(name, RDWR | CREAT | EXCL), -17);
    EQ(open_(name + "/x", RDONLY), -20);
    EQ(open_(name + "/x/y", WRONLY | CREAT), -20);
    EQ(open_(name + "/", RDONLY), -20);
    EQ(open_(name, RDONLY | DIRECTORY), -20);

    EQ(sys(WRITE, fd, "0123456789", 10), 10);
    EQ(sys(LSEEK, fd, 0, 1), 10);
    EQ(sys(LSEEK, fd, 2, 0), 2);
    char buffer[64] = {};
    EQ(sys(READ, fd, buffer, 3), 3);
    TRUE_(!memcmp(buffer, "234", 3));
    EQ(sys(LSEEK, fd, -1, 2), 9);
    EQ(sys(LSEEK, fd, -100, 1), -22);
    EQ(sys(LSEEK, fd, 0, 7), -22);
    EQ(sys(LSEEK, fd, 4, 0), 4);

    // Positions don't move the offset.
    EQ(sys(PREAD, fd, buffer, 4, 1), 4);
    TRUE_(!memcmp(buffer, "1234", 4));
    EQ(sys(PWRITE, fd, "ab", 2, 12), 2);
    EQ(sys(PREAD, fd, buffer, 64, 0), 14);
    TRUE_(!memcmp(buffer, "0123456789\0\0ab", 14));
    EQ(sys(PREAD, fd, buffer, 8, 100), 0);
    EQ(sys(PREAD, fd, buffer, 8, -5), -22);
    EQ(sys(LSEEK, fd, 0, 1), 4);

    IoVec out[3] = {{"AB", 2}, {nullptr, 0}, {"CD", 2}};
    EQ(sys(PWRITEV, fd, out, 3, 0), 4);
    char one[3] = {}, two[5] = {};
    IoVec in[2] = {{one, 3}, {two, 5}};
    EQ(sys(PREADV, fd, in, 2, 0), 8);
    TRUE_(!memcmp(one, "ABC", 3) && !memcmp(two, "D4567", 5));
    EQ(sys(LSEEK, fd, 0, 1), 4);
    EQ(sys(PREADV2, fd, in, 2, -1, 0, 0), 8); // -1 is the file's own offset
    EQ(sys(LSEEK, fd, 0, 1), 12);
    EQ(sys(PWRITEV2, fd, out, 3, 0, 0, 0x10), 4); // RWF_APPEND
    EQ(sys(PREADV2, fd, in, 2, 14, 0, 0), 4);
    EQ(sys(LSEEK, fd, 0, 1), 12);
    EQ(sys(PWRITEV2, fd, out, 3, 0, 0, 0x4000), -95);
    EQ(sys(PWRITEV2, fd, out, 3, 0, 0, 4), 4); // RWF_SYNC
    EQ(sys(LSEEK, fd, 0, 0), 0);
    EQ(sys(READV, fd, in, 2), 8);
    EQ(sys(LSEEK, fd, 0, 1), 8);

    EQ(sys(FTRUNCATE, fd, 3), 0);
    Stat s{};
    EQ(sys(FSTAT, fd, &s), 0);
    EQ(s.size, 3);
    EQ(sys(FTRUNCATE, fd, -1), -22);
    EQ(sys(TRUNCATE, name.c_str(), 6), 0);
    EQ(contents(name).size(), 6);
    EQ(sys(FSYNC, fd), 0);
    EQ(sys(FDATASYNC, fd), 0);
    EQ(sys(CLOSE, fd), 0);
    EQ(sys(CLOSE, fd), -9);
    EQ(sys(READ, fd, buffer, 1), -9);
    EQ(sys(READ, 1000, buffer, 1), -9);

    fd = open_(name, RDONLY);
    EQ(fd, 3);
    EQ(sys(WRITE, fd, "x", 1), -9);
    EQ(sys(FTRUNCATE, fd, 0), -22);
    EQ(sys(FSYNC, fd), 0);
    EQ(sys(CLOSE, fd), 0);
    fd = open_(name, WRONLY);
    EQ(sys(READ, fd, buffer, 1), -9);
    EQ(sys(CLOSE, fd), 0);

    // Appending, from two descriptors.
    create("log", "1");
    int64_t a = open_("log", WRONLY | APPEND), b = open_("log", WRONLY | APPEND);
    EQ(sys(WRITE, a, "2", 1), 1);
    EQ(sys(WRITE, b, "3", 1), 1);
    EQ(sys(LSEEK, a, 0, 0), 0);
    EQ(sys(WRITE, a, "4", 1), 1);
    EQ(sys(PWRITE, a, "5", 1, 0), 1); // Linux appends here too
    EQ(sys(LSEEK, a, 0, 1), 4);
    EQ(sys(CLOSE, a), 0);
    EQ(sys(CLOSE, b), 0);
    TRUE_(contents("log") == "12345");

    create("log", "");
    EQ(contents("log").size(), 0);

    fd = open_("/dev/null", RDWR);
    TRUE_(fd >= 0);
    EQ(sys(WRITE, fd, "abc", 3), 3);
    EQ(sys(READ, fd, buffer, 3), 0);
    EQ(sys(FSTAT, fd, &s), 0);
    EQ(s.mode & 0170000, 0020000);
    EQ(sys(CLOSE, fd), 0);
}

static void test_descriptors() {
    create("dup", "abcdef");
    int64_t fd = open_("dup", RDONLY);
    int64_t copy = sys(FCNTL, fd, 1030, 10);
    EQ(copy, 10);
    EQ(sys(FCNTL, copy, 1), 1);
    EQ(sys(FCNTL, fd, 1), 0);
    EQ(sys(FCNTL, fd, 3), 0);
    int64_t second = sys(DUP, fd);
    EQ(second, fd + 1);
    char c[2];
    EQ(sys(READ, fd, c, 2), 2);
    EQ(sys(READ, copy, c, 2), 2); // the offset is shared
    TRUE_(c[0] == 'c');
    EQ(sys(DUP2, fd, 20), 20);
    EQ(sys(CLOSE, fd), 0);
    EQ(sys(READ, 20, c, 2), 2);
    TRUE_(c[0] == 'e');
    EQ(sys(CLOSE, 20), 0);
    EQ(sys(CLOSE, copy), 0);
    EQ(sys(CLOSE, second), 0);
    // A dirty upper half of a `u32` does no harm.
    EQ(sys(CLOSE, 0xdeadbeef00000000ull + 500), -9);
    fd = sys(OPENAT, 0x12345678ffffff9cull, "dup", 0xabcdef0000000000ull, 0, 4);
    EQ(fd, 3);
    EQ(sys(CLOSE, 0xffffffff00000003ull), 0);
}

static void test_status() {
    create("stat", "12345");
    Stat s{}, f{}, at{};
    EQ(sys(STAT, "stat", &s), 0);
    EQ(s.size, 5);
    EQ(s.mode, 0100644);
    EQ(s.nlink, 1);
    TRUE_(s.ino != 0 && s.mtime > 1700000000 && s.ctime > 1700000000 && s.blksize == 4096);
    int64_t fd = open_("stat", RDONLY);
    EQ(sys(FSTAT, fd, &f), 0);
    TRUE_(f.ino == s.ino && f.dev == s.dev && f.size == 5 && f.mtime == s.mtime && f.mtime_ns == s.mtime_ns);
    EQ(sys(NEWFSTATAT, fd, "", &at, 0x1000), 0);
    EQ(at.ino, s.ino);
    EQ(sys(CLOSE, fd), 0);
    EQ(sys(NEWFSTATAT, FDCWD, "stat", &at, 0x100), 0);
    EQ(at.ino, s.ino);
    EQ(sys(LSTAT, "stat", &at), 0);
    EQ(sys(STAT, "stat/", &s), -20);
    EQ(sys(STAT, "nothing", &s), -2);
    EQ(sys(STAT, "stat/x", &s), -20);
    EQ(sys(STAT, "", &s), -2);
    EQ(sys(STAT, ".", &s), 0);
    EQ(s.mode, 040755);

    unsigned char x[256];
    EQ(sys(STATX, FDCWD, "stat", 0, 0xfff, x), 0);
    uint32_t major, minor;
    uint64_t size, ino;
    uint16_t mode;
    memcpy(&major, x + 136, 4);
    memcpy(&minor, x + 140, 4);
    memcpy(&size, x + 40, 8);
    memcpy(&ino, x + 32, 8);
    memcpy(&mode, x + 28, 2);
    uint64_t device = (uint64_t(major >> 12) << 44) | (uint64_t(minor >> 8) << 20) |
                      (uint64_t(major & 0xfff) << 8) | (minor & 0xff);
    TRUE_(size == 5 && ino == at.ino && mode == 0100644 && device == at.dev);
    EQ(sys(STATX, FDCWD, "nothing", 0, 0xfff, x), -2);

    create("tool.exe", "MZ");
    EQ(sys(STAT, "tool.exe", &s), 0);
    EQ(s.mode, 0100755);
    EQ(sys(ACCESS, "tool.exe", 1), 0);
    EQ(sys(ACCESS, "stat", 1), -13);
    EQ(sys(ACCESS, "nothing", 0), -2);

    // Permissions are the "read only" attribute.
    EQ(sys(CHMOD, "stat", 0444), 0);
    EQ(sys(STAT, "stat", &s), 0);
    EQ(s.mode, 0100444);
    EQ(sys(ACCESS, "stat", 2), -13);
    EQ(open_("stat", WRONLY), -13);
    EQ(open_("stat", WRONLY | CREAT | TRUNC), -13);
    fd = open_("stat", RDONLY);
    EQ(sys(FCHMOD, fd, 0100644), 0);
    EQ(sys(FSTAT, fd, &s), 0);
    EQ(s.mode, 0100644);
    EQ(sys(CLOSE, fd), 0);
    fd = open_("made-readonly", WRONLY | CREAT | EXCL, 0444);
    EQ(sys(WRITE, fd, "r", 1), 1);
    EQ(sys(FSTAT, fd, &s), 0);
    EQ(s.mode, 0100444);
    EQ(sys(CLOSE, fd), 0);
    EQ(sys(UNLINK, "made-readonly"), 0);

    int64_t times[4] = {1000000000, 123456700, 1100000000, 0x3ffffffe};
    EQ(sys(STAT, "stat", &s), 0);
    fd = open_("stat", RDONLY);
    EQ(sys(UTIMENSAT, fd, "", times, 0x1000), 0);
    EQ(sys(FSTAT, fd, &f), 0);
    TRUE_(f.atime == 1000000000 && f.atime_ns == 123456700 && f.mtime == s.mtime && f.mtime_ns == s.mtime_ns);
    EQ(sys(CLOSE, fd), 0);
    times[3] = 5;
    EQ(sys(UTIMENSAT, FDCWD, "stat", times, 0), 0);
    EQ(sys(STAT, "stat", &s), 0);
    TRUE_(s.mtime == 1100000000 && s.mtime_ns == 0);

    EQ(sys(LINKAT, FDCWD, "stat", FDCWD, "hard", 0), 0);
    EQ(sys(STAT, "hard", &f), 0);
    TRUE_(f.ino == s.ino && f.nlink == 2);
    EQ(sys(LINKAT, FDCWD, "stat", FDCWD, "hard", 0), -17);
    EQ(sys(UNLINK, "hard"), 0);
}

static void test_remove_and_rename() {
    create("old", "old");
    create("new", "new");
    int64_t held = open_("new", RDONLY);
    EQ(sys(RENAME, "old", "new"), 0); // over an open file
    TRUE_(contents("new") == "old");
    char buffer[8] = {};
    EQ(sys(READ, held, buffer, 8), 3);
    TRUE_(!memcmp(buffer, "new", 3));
    EQ(sys(CLOSE, held), 0);
    EQ(sys(RENAME, "old", "new"), -2);

    create("old", "1");
    EQ(sys(RENAMEAT2, FDCWD, "old", FDCWD, "new", 1), -17);
    EQ(sys(RENAMEAT2, FDCWD, "old", FDCWD, "new", 2), -22);
    EQ(sys(RENAMEAT2, FDCWD, "old", FDCWD, "інше", 1), 0);
    EQ(sys(CHMOD, "new", 0444), 0);
    EQ(sys(RENAME, "інше", "new"), 0); // over a read-only file
    TRUE_(contents("new") == "1");
    EQ(sys(RENAME, "new", "new"), 0);
    EQ(sys(RENAME, "new", "New"), 0);
    EQ(sys(RENAME, "New", "new"), 0);

    // An open file's name goes at once.
    held = open_("new", RDONLY);
    EQ(sys(UNLINK, "new"), 0);
    EQ(open_("new", RDONLY), -2);
    int64_t again = open_("new", WRONLY | CREAT | EXCL);
    TRUE_(again >= 0);
    EQ(sys(CLOSE, again), 0);
    EQ(sys(READ, held, buffer, 8), 1);
    EQ(sys(CLOSE, held), 0);
    EQ(sys(UNLINK, "new"), 0);
    EQ(sys(UNLINK, "new"), -2);

    EQ(sys(MKDIR, "d", 0777), 0);
    EQ(sys(MKDIR, "d", 0777), -17);
    EQ(sys(MKDIR, "d/", 0777), -17);
    EQ(sys(MKDIR, "none/d", 0777), -2);
    create("d/f", "f");
    EQ(sys(MKDIR, "d/f", 0777), -17);
    EQ(sys(MKDIR, "d/f/g", 0777), -20);
    EQ(sys(UNLINK, "d"), -21);
    EQ(sys(RMDIR, "d"), -39);
    EQ(sys(RMDIR, "d/f"), -20);
    EQ(sys(RMDIR, "none"), -2);
    EQ(open_("d", WRONLY), -21);
    EQ(open_("d", RDONLY | CREAT), -21);
    EQ(sys(RENAME, "d", "d/inner"), -22);

    EQ(sys(MKDIR, "e", 0777), 0);
    create("plain", "");
    EQ(sys(RENAME, "plain", "e"), -21);
    EQ(sys(RENAME, "e", "plain"), -20);
    EQ(sys(RENAME, "e", "d"), -39);
    EQ(sys(RENAME, "d", "e"), 0); // onto an empty directory
    TRUE_(contents("e/f") == "f");
    EQ(sys(UNLINK, "e\\f"), 0);
    EQ(sys(RMDIR, "e/"), 0);
    EQ(sys(UNLINK, "plain"), 0);
}

static void test_directories() {
    EQ(sys(MKDIRAT, FDCWD, "tree", 0777), 0);
    int64_t tree = open_("tree", RDONLY | DIRECTORY | CLOEXEC);
    TRUE_(tree >= 0);
    char c;
    EQ(sys(READ, tree, &c, 1), -21);
    std::set<std::string> wanted;
    for (int i = 0; i < 300; i++) {
        std::string name = "запис-" + std::to_string(i);
        int64_t fd = sys(OPENAT, tree, name.c_str(), WRONLY | CREAT, 0666);
        TRUE_(fd >= 0);
        EQ(sys(CLOSE, fd), 0);
        wanted.insert(name);
    }
    EQ(sys(MKDIRAT, tree, "sub", 0777), 0);
    wanted.insert("sub");

    for (unsigned room : {4096u, 280u}) {
        std::set<std::string> seen;
        for (const Listed& entry : list(tree, room)) {
            if (entry.name == "." || entry.name == "..") continue;
            seen.insert(entry.name);
            EQ(entry.type, entry.name == "sub" ? 4 : 8);
            if (entry.name == "sub") {
                Stat s{};
                EQ(sys(NEWFSTATAT, tree, "sub", &s, 0x100), 0);
                EQ(s.ino, entry.ino);
            }
        }
        TRUE_(seen == wanted);
        EQ(sys(LSEEK, tree, 0, 0), 0);
    }
    unsigned char tiny[8];
    EQ(sys(GETDENTS64, tree, tiny, 8), -22);
    int64_t file = sys(OPENAT, tree, "sub/inner", WRONLY | CREAT, 0666);
    EQ(sys(GETDENTS64, file, tiny, 8), -20);
    EQ(sys(OPENAT, file, "x", RDONLY, 0), -20);
    EQ(sys(OPENAT, 900, "x", RDONLY, 0), -9);
    EQ(sys(CLOSE, file), 0);

    // As remove_dir_all does: each directory is still open when it is removed.
    int64_t sub = sys(OPENAT, tree, "sub", RDONLY | DIRECTORY | NOFOLLOW, 0);
    EQ(sys(OPENAT, sub, "inner", RDONLY | DIRECTORY | NOFOLLOW, 0), -20);
    EQ(sys(UNLINKAT, sub, "inner", 0), 0);
    EQ(sys(UNLINKAT, tree, "sub", 0x200), 0);
    EQ(sys(CLOSE, sub), 0);
    wanted.erase("sub");
    for (const std::string& name : wanted) EQ(sys(UNLINKAT, tree, name.c_str(), 0), 0);
    EQ(sys(UNLINKAT, FDCWD, "tree", 0x200), 0);
    EQ(sys(CLOSE, tree), 0);
    Stat s{};
    EQ(sys(STAT, "tree", &s), -2);
}

static void test_paths() {
    char cwd[4096], small[4];
    int64_t n = sys(GETCWD, cwd, sizeof cwd);
    TRUE_(n > 4 && cwd[0] == '/' && cwd[2] == ':' && !strchr(cwd, '\\') && strlen(cwd) + 1 == size_t(n));
    EQ(sys(GETCWD, small, sizeof small), -34);

    create("шлях", "p");
    std::string absolute = std::string(cwd) + "/шлях";
    TRUE_(contents(absolute) == "p");           // /C:/...
    TRUE_(contents(absolute.substr(1)) == "p"); // C:/...
    std::string back = absolute.substr(1);
    for (char& it : back)
        if (it == '/') it = '\\';
    TRUE_(contents(back) == "p");
    // std takes "C:/..." for relative, and joins it to the current directory.
    TRUE_(contents(std::string(cwd) + "/" + absolute.substr(1)) == "p");
    TRUE_(contents("\\\\?\\" + back) == "p");
    TRUE_(contents("./none/../шлях") == "p");

    EQ(sys(MKDIR, "в", 0777), 0);
    EQ(sys(CHDIR, "в"), 0);
    TRUE_(contents("../шлях") == "p");
    EQ(sys(CHDIR, ".."), 0);
    EQ(sys(CHDIR, "шлях"), -20);
    EQ(sys(CHDIR, "none"), -2);
    EQ(sys(RMDIR, "в"), 0);

    // Longer than MAX_PATH.
    std::vector<std::string> made;
    std::string deep = "long";
    for (int i = 0; i < 5; i++) {
        EQ(sys(MKDIR, deep.c_str(), 0777), 0);
        made.push_back(deep);
        deep += "/" + std::string(70, 'd');
    }
    create(deep, "deep");
    TRUE_(contents(deep) == "deep");
    EQ(sys(RENAME, deep.c_str(), (deep + "2").c_str()), 0);
    EQ(sys(UNLINK, (deep + "2").c_str()), 0);
    for (auto it = made.rbegin(); it != made.rend(); ++it) EQ(sys(RMDIR, it->c_str()), 0);

    char link[4096];
    int64_t length = sys(READLINK, "/proc/self/exe", link, sizeof link);
    TRUE_(length > 0 && link[0] == '/' && std::string(link, size_t(length)).find("test_io.exe") != std::string::npos);
    EQ(sys(READLINK, "шлях", link, sizeof link), -22);
    EQ(sys(READLINK, "none", link, sizeof link), -2);

    int64_t made_link = sys(SYMLINK, "шлях", "link");
    if (made_link == -1) {
        printf("note: no right to make symbolic links; their tests are skipped\n");
    } else {
        EQ(made_link, 0);
        Stat s{};
        EQ(sys(LSTAT, "link", &s), 0);
        EQ(s.mode & 0170000, 0120000);
        EQ(sys(STAT, "link", &s), 0);
        EQ(s.mode & 0170000, 0100000);
        length = sys(READLINK, "link", link, sizeof link);
        TRUE_(length > 0 && std::string(link, size_t(length)) == "шлях");
        EQ(open_("link", RDONLY | NOFOLLOW), -40);
        EQ(sys(UNLINK, "link"), 0);
        EQ(sys(STAT, "шлях", &s), 0);
    }
    EQ(sys(UNLINK, "шлях"), 0);
}

static void test_locks() {
    create("lock", "data");
    int64_t a = open_("lock", RDWR), b = open_("lock", RDWR);
    EQ(sys(FLOCK, a, 2), 0);
    EQ(sys(FLOCK, b, 2 | 4), -11);
    EQ(sys(FLOCK, b, 1 | 4), -11);
    char c[4];
    EQ(sys(READ, b, c, 4), 4); // a lock stops no reading
    EQ(sys(FLOCK, a, 1), 0);
    EQ(sys(FLOCK, b, 1 | 4), 0);
    EQ(sys(FLOCK, a, 8), 0);
    EQ(sys(FLOCK, b, 8), 0);
    EQ(sys(FLOCK, a, 2 | 4), 0);
    EQ(sys(CLOSE, a), 0); // closing unlocks
    EQ(sys(FLOCK, b, 2 | 4), 0);
    EQ(sys(CLOSE, b), 0);
}

static void test_pipes() {
    int32_t ends[2];
    EQ(sys(PIPE2, ends, CLOEXEC), 0);
    IoVec parts[2] = {{"ab", 2}, {"cd", 2}};
    EQ(sys(WRITEV, ends[1], parts, 2), 4);
    char one[8], two[8];
    IoVec in[2] = {{one, 8}, {two, 8}};
    EQ(sys(READV, ends[0], in, 2), 4);
    TRUE_(!memcmp(one, "abcd", 4));
    EQ(sys(LSEEK, ends[0], 0, 1), -29);
    EQ(sys(PREAD, ends[0], one, 1, 0), -29);
    EQ(sys(PWRITE, ends[1], one, 1, 0), -29);
    EQ(sys(FSYNC, ends[1]), -22);
    EQ(sys(IOCTL, ends[1], 0x5401, one), -25);
    Stat s{};
    EQ(sys(FSTAT, ends[0], &s), 0);
    EQ(s.mode, 010600);
    EQ(sys(WRITE, ends[0], "x", 1), -9);

    // A reader that waits doesn't stop other calls.
    char got = 0;
    std::thread reader([&] { EQ(sys(READ, ends[0], &got, 1), 1); });
    Sleep(50);
    EQ(sys(FSTAT, ends[0], &s), 0);
    EQ(sys(WRITE, ends[1], "z", 1), 1);
    reader.join();
    TRUE_(got == 'z');

    EQ(sys(CLOSE, ends[1]), 0);
    EQ(sys(READ, ends[0], one, 8), 0);
    EQ(sys(CLOSE, ends[0]), 0);
    EQ(sys(PIPE2, ends, 0), 0);
    EQ(sys(CLOSE, ends[0]), 0);
    EQ(sys(WRITE, ends[1], "x", 1), -32);
    EQ(sys(CLOSE, ends[1]), 0);
}

static void test_standard_handles() {
    std::string text = "привіт\r\nsecond line\n";
    Run r = run("echo", text, nullptr, false, false);
    EQ(r.code, 0);
    TRUE_(r.out == text); // bytes pass through pipes unchanged
    TRUE_(r.err == "кінець\n");
    r = run("report", "", nullptr, false, false);
    EQ(r.code, 0);
    TRUE_(r.err == "паніка" && r.out.empty());
    EQ(run("broken", "", nullptr, true, false).code, 0);
    r = run("redirected", "", L"redirected.txt", false, false);
    EQ(r.code, 0);
    TRUE_(contents("redirected.txt") == "aXYdef!");
    EQ(run("closed", "", nullptr, false, true).code, 0);
}

static void test_console() {
    wchar_t self[32768];
    GetModuleFileNameW(nullptr, self, 32768);
    std::wstring command = L"\"" + std::wstring(self) + L"\" --child console";
    STARTUPINFOW start{};
    start.cb = sizeof start;
    PROCESS_INFORMATION process{};
    TRUE_(CreateProcessW(self, &command[0], nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr, nullptr, &start,
                         &process));
    DWORD code = 1000;
    if (WaitForSingleObject(process.hProcess, 20000) == WAIT_TIMEOUT) TerminateProcess(process.hProcess, 1001);
    WaitForSingleObject(process.hProcess, 5000);
    GetExitCodeProcess(process.hProcess, &code);
    EQ(code, 0);
    CloseHandle(process.hProcess);
    CloseHandle(process.hThread);
}

static void test_threads() {
    constexpr int THREADS = 8, BLOCKS = 200, BYTES = 512;
    int64_t fd = open_("shared", RDWR | CREAT | TRUNC);
    EQ(sys(WRITE, fd, "start", 5), 5);
    EQ(sys(LSEEK, fd, 3, 0), 3);
    std::vector<std::thread> threads;
    for (int t = 0; t < THREADS; t++) {
        threads.emplace_back([=] {
            std::vector<char> out(BYTES, char('a' + t)), in(BYTES);
            for (int i = 0; i < BLOCKS; i++) {
                int64_t at = 1024 + int64_t(i * THREADS + t) * BYTES;
                EQ(sys(PWRITE, fd, out.data(), BYTES, at), BYTES);
                EQ(sys(PREAD, fd, in.data(), BYTES, at), BYTES);
                TRUE_(in == out);
                // Descriptors come and go meanwhile.
                int64_t other = open_("shared", RDONLY);
                TRUE_(other >= 3);
                EQ(sys(CLOSE, other), 0);
            }
        });
    }
    for (auto& it : threads) it.join();
    EQ(sys(LSEEK, fd, 0, 1), 3);
    EQ(sys(LSEEK, fd, 0, 2), 1024 + THREADS * BLOCKS * BYTES);
    EQ(sys(CLOSE, fd), 0);

    fd = open_("appended", WRONLY | CREAT | TRUNC | APPEND);
    threads.clear();
    for (int t = 0; t < THREADS; t++) {
        threads.emplace_back([=] {
            IoVec parts[2] = {{"abc", 3}, {"\n", 1}};
            for (int i = 0; i < 300; i++) EQ(sys(WRITEV, fd, parts, 2), 4);
        });
    }
    for (auto& it : threads) it.join();
    EQ(sys(CLOSE, fd), 0);
    std::string all = contents("appended");
    EQ(all.size(), THREADS * 300 * 4);
    bool whole = true;
    for (size_t i = 0; i < all.size(); i += 4) whole = whole && all.compare(i, 4, "abc\n") == 0;
    TRUE_(whole);
}

static void test_unhandled() {
    for (uint64_t number : {7ull, 9ull, 41ull, 60ull, 202ull, 228ull, 231ull, 318ull, 326ull, 999999ull})
        EQ(sys(number), -38);
    EQ(sys(FCNTL, 1, 6), -38);
    EQ(sys(IOCTL, 1, 0x1234), -38);
    EQ(sys(READ, 77, nullptr, 0), -9);
    EQ(sys(STAT, nullptr, nullptr), -14);
    EQ(sys(OPEN, "\xff\xfe", 0), -22);
}

int main(int argc, char** argv) {
    if (argc == 3 && !strcmp(argv[1], "--child")) return child(argv[2]);
    if (argc != 2 || !SetCurrentDirectoryA(argv[1])) {
        printf("usage: test_io <an empty directory>\n");
        return 2;
    }
    test_files();
    test_descriptors();
    test_status();
    test_remove_and_rename();
    test_directories();
    test_paths();
    test_locks();
    test_pipes();
    test_standard_handles();
    test_console();
    test_threads();
    test_unhandled();
    printf("%d checks, %d failures\n", checks.load(), failures.load());
    return failures ? 1 : 0;
}
