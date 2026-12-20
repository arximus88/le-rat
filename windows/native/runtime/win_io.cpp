// Linux x86-64 file system calls, as Rattle's std and compiler make them, on Win32.
//
// win_io(number, a..f): `number` is the Linux x86-64 system call number, a..f are its
// arguments in Linux order. The result is the call's result, or -errno. -38 (ENOSYS)
// means that this module doesn't handle the call. Memory, threads, time, randomness,
// processes and sockets belong to other modules.
//
// Build: cl /std:c++17 /EHsc /MT /c win_io.cpp   (links with kernel32.lib only)

#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef NTDDI_VERSION
#define NTDDI_VERSION 0x0A000006
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <winioctl.h>

#ifndef FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE
#define FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE 0x00000040 // the SDK hides it below RS5
#endif

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include <new>
#include <string>
#include <vector>

extern "C" int64_t win_io(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d,
                          uint64_t e, uint64_t f) noexcept;

namespace {

// ---- Linux's numbers

enum : int64_t {
    E_PERM = -1, E_NOENT = -2, E_IO = -5, E_BADF = -9, E_AGAIN = -11, E_NOMEM = -12,
    E_ACCES = -13, E_FAULT = -14, E_BUSY = -16, E_EXIST = -17, E_XDEV = -18, E_NOTDIR = -20,
    E_ISDIR = -21, E_INVAL = -22, E_MFILE = -24, E_NOTTY = -25, E_NOSPC = -28, E_SPIPE = -29,
    E_ROFS = -30, E_PIPE = -32, E_RANGE = -34, E_NAMETOOLONG = -36, E_NOSYS = -38,
    E_NOTEMPTY = -39, E_LOOP = -40, E_OPNOTSUPP = -95,
};

constexpr uint32_t O_WRONLY_ = 01, O_RDWR_ = 02, O_ACCMODE_ = 03, O_CREAT_ = 0100, O_EXCL_ = 0200,
    O_TRUNC_ = 01000, O_APPEND_ = 02000, O_NONBLOCK_ = 04000, O_DSYNC_ = 010000,
    O_DIRECTORY_ = 0200000, O_NOFOLLOW_ = 0400000, O_CLOEXEC_ = 02000000, O_PATH_ = 010000000,
    O_TMPFILE_BIT = 020000000;
constexpr uint32_t AT_FDCWD_ = 0xffffff9cu, AT_SYMLINK_NOFOLLOW_ = 0x100, AT_REMOVEDIR_ = 0x200,
    AT_SYMLINK_FOLLOW_ = 0x400, AT_EMPTY_PATH_ = 0x1000;

constexpr uint32_t S_IFIFO_ = 0010000, S_IFCHR_ = 0020000, S_IFDIR_ = 0040000, S_IFREG_ = 0100000,
    S_IFLNK_ = 0120000;

constexpr int64_t CURRENT = -1;             // "use the file's own offset"
constexpr uint64_t MAX_TRANSFER = 0x7ffff000; // as Linux
constexpr size_t MAX_PATH_UTF8 = 32767 * 3;
constexpr size_t MAX_FDS = 65536;

struct IoVec {
    void* base;
    size_t len;
};

struct LinuxStat {
    uint64_t dev, ino, nlink;
    uint32_t mode, uid, gid, pad;
    uint64_t rdev;
    int64_t size, blksize, blocks;
    int64_t atime, atime_ns, mtime, mtime_ns, ctime, ctime_ns;
    int64_t reserved[3];
};
static_assert(sizeof(LinuxStat) == 144, "x86-64 struct stat");

struct LinuxTime {
    int64_t seconds, nanoseconds;
};

// ---- Errors

int64_t errno_of(DWORD error) {
    switch (error) {
    case ERROR_FILE_NOT_FOUND:
    case ERROR_PATH_NOT_FOUND:
    case ERROR_INVALID_DRIVE:
    case ERROR_BAD_NETPATH:
    case ERROR_BAD_NET_NAME:
    case ERROR_INVALID_NAME:
    case ERROR_BAD_PATHNAME: return E_NOENT;
    case ERROR_ACCESS_DENIED:
    case ERROR_DELETE_PENDING: return E_ACCES;
    case ERROR_SHARING_VIOLATION:
    case ERROR_LOCK_VIOLATION:
    case ERROR_BUSY:
    case ERROR_USER_MAPPED_FILE: return E_BUSY;
    case ERROR_FILE_EXISTS:
    case ERROR_ALREADY_EXISTS: return E_EXIST;
    case ERROR_NOT_SAME_DEVICE: return E_XDEV;
    case ERROR_DIRECTORY: return E_NOTDIR;
    case ERROR_DIR_NOT_EMPTY: return E_NOTEMPTY;
    case ERROR_DISK_FULL:
    case ERROR_HANDLE_DISK_FULL: return E_NOSPC;
    case ERROR_WRITE_PROTECT: return E_ROFS;
    case ERROR_BROKEN_PIPE:
    case ERROR_NO_DATA:
    case ERROR_PIPE_NOT_CONNECTED: return E_PIPE;
    case ERROR_FILENAME_EXCED_RANGE: return E_NAMETOOLONG;
    case ERROR_TOO_MANY_OPEN_FILES: return E_MFILE;
    case ERROR_NOT_ENOUGH_MEMORY:
    case ERROR_OUTOFMEMORY: return E_NOMEM;
    case ERROR_INVALID_HANDLE: return E_BADF;
    case ERROR_PRIVILEGE_NOT_HELD: return E_PERM;
    case ERROR_NOT_SUPPORTED:
    case ERROR_INVALID_FUNCTION: return E_OPNOTSUPP;
    case ERROR_CANT_RESOLVE_FILENAME: return E_LOOP;
    case ERROR_NEGATIVE_SEEK:
    case ERROR_INVALID_PARAMETER: return E_INVAL;
    default: return E_IO;
    }
}

int64_t last_errno() { return errno_of(GetLastError()); }

struct Handle {
    HANDLE h = INVALID_HANDLE_VALUE;
    explicit Handle(HANDLE it) : h(it) {}
    ~Handle() {
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
    }
    Handle(const Handle&) = delete;
    Handle& operator=(const Handle&) = delete;
    explicit operator bool() const { return h != INVALID_HANDLE_VALUE; }
    HANDLE release() {
        HANDLE it = h;
        h = INVALID_HANDLE_VALUE;
        return it;
    }
};

constexpr DWORD SHARE_ALL = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

HANDLE open_existing(const std::wstring& path, DWORD access, bool follow) {
    DWORD flags = FILE_FLAG_BACKUP_SEMANTICS | (follow ? 0 : FILE_FLAG_OPEN_REPARSE_POINT);
    return CreateFileW(path.c_str(), access, SHARE_ALL, nullptr, OPEN_EXISTING, flags, nullptr);
}

// ---- Open files

enum class Kind { Disk, Directory, Pipe, Console, Character };

struct Entry {
    uint64_t ino;
    uint8_t type;
    std::string name;
};

// What Linux calls an open file description: descriptors made by dup share one.
struct File {
    HANDLE handle;
    bool owned;
    Kind kind;
    uint32_t flags; // Linux's open flags
    bool inherited; // a standard handle, whose access isn't known

    std::recursive_mutex io; // the file's offset, and a directory's cursor
    std::mutex output;   // a console's `partial`
    std::string partial; // the start of a UTF-8 character that is yet to be written
    std::mutex input;    // a console's `typed`
    std::string typed;   // input that is yet to be read

    std::vector<Entry> entries;
    size_t next_entry = 0;
    bool restart = true;
    bool listed = false;
    int64_t cookie = 0;

    std::mutex locking;
    bool locked = false;

    File(HANDLE h, bool own, Kind k, uint32_t fl, bool std_handle = false)
        : handle(h), owned(own), kind(k), flags(fl), inherited(std_handle) {}
    ~File() {
        if (owned) CloseHandle(handle);
    }
};

using FilePtr = std::shared_ptr<File>;

struct Slot {
    FilePtr file;
    bool cloexec = false;
};

Kind kind_of(HANDLE h) {
    switch (GetFileType(h)) {
    case FILE_TYPE_PIPE: return Kind::Pipe;
    case FILE_TYPE_CHAR: {
        DWORD mode;
        return GetConsoleMode(h, &mode) ? Kind::Console : Kind::Character;
    }
    default: {
        FILE_BASIC_INFO basic;
        if (GetFileInformationByHandleEx(h, FileBasicInfo, &basic, sizeof basic) &&
            (basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY))
            return Kind::Directory;
        return Kind::Disk;
    }
    }
}

struct Table {
    std::mutex mutex;
    std::vector<Slot> slots;

    Table() {
        const DWORD standard[3] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
        slots.resize(3);
        for (int i = 0; i < 3; i++) {
            HANDLE h = GetStdHandle(standard[i]);
            if (h == nullptr || h == INVALID_HANDLE_VALUE) continue;
            slots[i].file = std::make_shared<File>(h, false, kind_of(h), O_RDWR_, true);
        }
    }

    FilePtr get(uint32_t fd) {
        std::lock_guard<std::mutex> guard(mutex);
        return fd < slots.size() ? slots[fd].file : nullptr;
    }

    // The lowest free descriptor from `first`, as Linux gives.
    int64_t add(FilePtr file, bool cloexec, uint32_t first = 0) {
        std::lock_guard<std::mutex> guard(mutex);
        size_t fd = first;
        while (fd < slots.size() && slots[fd].file) fd++;
        if (fd >= MAX_FDS) return E_MFILE;
        if (fd >= slots.size()) slots.resize(fd + 1);
        slots[fd] = Slot{std::move(file), cloexec};
        return static_cast<int64_t>(fd);
    }
};

Table& table() {
    static Table* it = new Table(); // never destroyed: threads may outlive main
    return *it;
}

// ---- Paths

bool to_wide(const char* text, size_t length, std::wstring& out) {
    out.clear();
    if (length == 0) return true;
    int size = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, static_cast<int>(length), nullptr, 0);
    if (size <= 0) return false;
    out.resize(size);
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, static_cast<int>(length), &out[0], size);
    return true;
}

std::string to_utf8(const wchar_t* text, size_t length) {
    std::string out;
    if (length == 0) return out;
    int size = WideCharToMultiByte(CP_UTF8, 0, text, static_cast<int>(length), nullptr, 0, nullptr, nullptr);
    out.resize(size);
    WideCharToMultiByte(CP_UTF8, 0, text, static_cast<int>(length), &out[0], size, nullptr, nullptr);
    return out;
}

bool is_letter(wchar_t c) { return (c >= L'a' && c <= L'z') || (c >= L'A' && c <= L'Z'); }

// Without a \\?\ prefix.
std::wstring plain(std::wstring path) {
    if (path.rfind(L"\\\\?\\UNC\\", 0) == 0) return L"\\\\" + path.substr(8);
    if (path.rfind(L"\\\\?\\", 0) == 0) return path.substr(4);
    return path;
}

// A Win32 path as std sees it: absolute paths begin with '/', as in "/C:/dir" and "//server/share".
std::string to_linux(const std::wstring& path) {
    std::wstring it = plain(path);
    std::replace(it.begin(), it.end(), L'\\', L'/');
    if (it.size() >= 2 && is_letter(it[0]) && it[1] == L':') it.insert(it.begin(), L'/');
    return to_utf8(it.data(), it.size());
}

// "/C:/x", and also "anything/C:/x", names C:\x, since no file's name may be "C:". This lets std
// join a current directory with a Windows path, which it takes for a relative one.
std::wstring from_linux(std::wstring it) {
    std::replace(it.begin(), it.end(), L'/', L'\\');
    for (size_t i = it.size() >= 3 ? it.size() - 3 : 0; it.size() >= 3; i--) {
        if (it[i] == L'\\' && is_letter(it[i + 1]) && it[i + 2] == L':' &&
            (i + 3 == it.size() || it[i + 3] == L'\\')) {
            it.erase(0, i + 1);
            break;
        }
        if (i == 0) break;
    }
    if (it.size() == 2 && is_letter(it[0]) && it[1] == L':') it += L'\\';
    return it;
}

int64_t final_path(HANDLE h, std::wstring& out) {
    std::vector<wchar_t> buffer(512);
    for (;;) {
        DWORD size = GetFinalPathNameByHandleW(h, buffer.data(), static_cast<DWORD>(buffer.size()), 0);
        if (size == 0) return last_errno();
        if (size < buffer.size()) {
            out = plain(std::wstring(buffer.data(), size));
            return 0;
        }
        buffer.resize(size + 1);
    }
}

struct Path {
    std::wstring full;
    bool slash = false; // it ended with '/', so it has to be a directory
};

int64_t read_string(uint64_t address, std::wstring& out) {
    const char* text = reinterpret_cast<const char*>(address);
    if (!text) return E_FAULT;
    size_t length = strnlen(text, MAX_PATH_UTF8);
    if (length == MAX_PATH_UTF8) return E_NAMETOOLONG;
    return to_wide(text, length, out) ? 0 : E_INVAL;
}

// Windows can't enter a directory whose name is longer than MAX_PATH, so this keeps such a one.
std::mutex deep_lock;
std::wstring deep_directory;

int64_t resolve(uint32_t directory, uint64_t address, Path& out) {
    std::wstring it;
    if (int64_t error = read_string(address, it)) return error;
    if (it.empty()) return E_NOENT;
    if (it == L"/dev/null") {
        out.full = L"NUL";
        return 0;
    }

    it = from_linux(std::move(it));
    out.slash = it.size() > 1 && it.back() == L'\\';
    bool absolute = it[0] == L'\\' || (it.size() >= 2 && it[1] == L':');
    if (!absolute && directory != AT_FDCWD_) {
        FilePtr base = table().get(directory);
        if (!base) return E_BADF;
        if (base->kind != Kind::Directory) return E_NOTDIR;
        std::wstring prefix;
        if (int64_t error = final_path(base->handle, prefix)) return error;
        if (prefix.back() != L'\\') prefix += L'\\';
        it = prefix + it;
    }

    if (!absolute && directory == AT_FDCWD_) {
        std::lock_guard<std::mutex> guard(deep_lock);
        if (!deep_directory.empty()) it = deep_directory + L'\\' + it;
    }

    if (it.rfind(L"\\\\?\\", 0) != 0) {
        std::vector<wchar_t> buffer(512);
        for (;;) {
            DWORD size = GetFullPathNameW(it.c_str(), static_cast<DWORD>(buffer.size()), buffer.data(), nullptr);
            if (size == 0) return last_errno();
            if (size < buffer.size()) {
                it.assign(buffer.data(), size);
                break;
            }
            buffer.resize(size + 1);
        }
    }
    while (it.size() > 3 && it.back() == L'\\') it.pop_back();
    if (it.size() >= 240 && it.rfind(L"\\\\?\\", 0) != 0 && it.rfind(L"\\\\.\\", 0) != 0) {
        it = it.rfind(L"\\\\", 0) == 0 ? L"\\\\?\\UNC\\" + it.substr(2) : L"\\\\?\\" + it;
    }
    out.full = std::move(it);
    return 0;
}

// Linux tells a missing name apart from a file that stands where a directory should.
int64_t path_error(const std::wstring& path, DWORD error) {
    if (error == ERROR_PATH_NOT_FOUND || error == ERROR_FILE_NOT_FOUND || error == ERROR_INVALID_NAME) {
        std::wstring parent = path;
        for (;;) {
            size_t at = parent.find_last_of(L'\\');
            if (at == std::wstring::npos || at < 3) break;
            parent.resize(at);
            DWORD attributes = GetFileAttributesW(parent.c_str());
            if (attributes != INVALID_FILE_ATTRIBUTES)
                return (attributes & FILE_ATTRIBUTE_DIRECTORY) ? E_NOENT : E_NOTDIR;
        }
    }
    return errno_of(error);
}

// A symbolic link or a junction. Other reparse points, such as cloud files, act as what they are.
bool is_link(HANDLE h) {
    FILE_ATTRIBUTE_TAG_INFO tag;
    if (!GetFileInformationByHandleEx(h, FileAttributeTagInfo, &tag, sizeof tag)) return false;
    return (tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
           (tag.ReparseTag == IO_REPARSE_TAG_SYMLINK || tag.ReparseTag == IO_REPARSE_TAG_MOUNT_POINT);
}

// ---- Links

// REPARSE_DATA_BUFFER, which only the driver kit declares.
struct ReparseData {
    ULONG tag;
    USHORT length, reserved;
    USHORT substitute_offset, substitute_length, print_offset, print_length;
    union {
        struct {
            ULONG flags;
            WCHAR text[1];
        } symlink;
        WCHAR junction[1];
    };
};

int64_t link_target(HANDLE h, std::string& out) {
    std::vector<unsigned char> buffer(MAXIMUM_REPARSE_DATA_BUFFER_SIZE);
    DWORD size = 0;
    if (!DeviceIoControl(h, FSCTL_GET_REPARSE_POINT, nullptr, 0, buffer.data(),
                         static_cast<DWORD>(buffer.size()), &size, nullptr)) {
        DWORD error = GetLastError();
        return error == ERROR_NOT_A_REPARSE_POINT ? E_INVAL : errno_of(error);
    }
    const auto* data = reinterpret_cast<const ReparseData*>(buffer.data());
    const WCHAR* text;
    if (data->tag == IO_REPARSE_TAG_SYMLINK) text = data->symlink.text;
    else if (data->tag == IO_REPARSE_TAG_MOUNT_POINT) text = data->junction;
    else return E_INVAL;

    std::wstring target(text + data->print_offset / 2, data->print_length / 2);
    if (target.empty()) {
        target.assign(text + data->substitute_offset / 2, data->substitute_length / 2);
        if (target.rfind(L"\\??\\", 0) == 0) target.erase(0, 4);
    }
    out = to_linux(target);
    return 0;
}

// ---- Status

LinuxTime unix_time(int64_t ticks) {
    ticks -= 116444736000000000LL;
    int64_t seconds = ticks / 10000000, rest = ticks % 10000000;
    if (rest < 0) {
        seconds--;
        rest += 10000000;
    }
    return {seconds, rest * 100};
}

constexpr uint64_t NULL_DEVICE = 1 << 8 | 3; // Linux's number for /dev/null

struct Status {
    LinuxStat stat{};
    LinuxTime born{};
};

bool is_program(HANDLE h) {
    alignas(FILE_NAME_INFO) unsigned char buffer[sizeof(FILE_NAME_INFO) + 1024 * sizeof(WCHAR)];
    auto* info = reinterpret_cast<FILE_NAME_INFO*>(buffer);
    if (!GetFileInformationByHandleEx(h, FileNameInfo, info, sizeof buffer)) return false;
    size_t length = info->FileNameLength / sizeof(WCHAR);
    if (length < 4) return false;
    const wchar_t* end = info->FileName + length - 4;
    return !_wcsnicmp(end, L".exe", 4) || !_wcsnicmp(end, L".cmd", 4) || !_wcsnicmp(end, L".bat", 4) ||
           !_wcsnicmp(end, L".com", 4);
}

int64_t status_of(HANDLE h, Kind kind, Status& out) {
    LinuxStat& s = out.stat;
    s.blksize = 4096;
    s.nlink = 1;
    if (kind == Kind::Pipe) {
        s.mode = S_IFIFO_ | 0600;
        return 0;
    }
    if (kind == Kind::Console || kind == Kind::Character) {
        s.mode = S_IFCHR_ | 0666;
        if (kind == Kind::Character) s.rdev = NULL_DEVICE;
        return 0;
    }

    BY_HANDLE_FILE_INFORMATION info;
    FILE_BASIC_INFO basic;
    FILE_STANDARD_INFO standard;
    if (!GetFileInformationByHandle(h, &info) ||
        !GetFileInformationByHandleEx(h, FileBasicInfo, &basic, sizeof basic) ||
        !GetFileInformationByHandleEx(h, FileStandardInfo, &standard, sizeof standard))
        return last_errno();

    s.dev = info.dwVolumeSerialNumber;
    s.ino = (static_cast<uint64_t>(info.nFileIndexHigh) << 32) | info.nFileIndexLow;
    s.nlink = standard.NumberOfLinks;
    bool readonly = (basic.FileAttributes & FILE_ATTRIBUTE_READONLY) != 0;

    if (is_link(h)) {
        std::string target;
        if (int64_t error = link_target(h, target)) return error;
        s.mode = S_IFLNK_ | 0777;
        s.size = static_cast<int64_t>(target.size());
    } else if (basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
        s.mode = S_IFDIR_ | 0755; // Windows ignores "read only" on a directory
        s.size = 4096;
        s.blocks = 8;
    } else {
        uint32_t permissions = is_program(h) ? 0755 : 0644;
        if (readonly) permissions &= ~0222u;
        s.mode = S_IFREG_ | permissions;
        s.size = standard.EndOfFile.QuadPart;
        s.blocks = (standard.AllocationSize.QuadPart + 511) / 512;
    }

    LinuxTime accessed = unix_time(basic.LastAccessTime.QuadPart);
    LinuxTime modified = unix_time(basic.LastWriteTime.QuadPart);
    LinuxTime changed = unix_time(basic.ChangeTime.QuadPart);
    s.atime = accessed.seconds, s.atime_ns = accessed.nanoseconds;
    s.mtime = modified.seconds, s.mtime_ns = modified.nanoseconds;
    s.ctime = changed.seconds, s.ctime_ns = changed.nanoseconds;
    out.born = unix_time(basic.CreationTime.QuadPart);
    return 0;
}

int64_t status_at(uint32_t directory, uint64_t path_address, uint32_t flags, Status& out) {
    const char* text = reinterpret_cast<const char*>(path_address);
    if ((flags & AT_EMPTY_PATH_) && (!text || !*text) && directory != AT_FDCWD_) {
        FilePtr file = table().get(directory);
        if (!file) return E_BADF;
        return status_of(file->handle, file->kind, out);
    }
    Path path;
    if ((flags & AT_EMPTY_PATH_) && text && !*text) {
        if (int64_t error = resolve(AT_FDCWD_, reinterpret_cast<uint64_t>("."), path)) return error;
    } else if (int64_t error = resolve(directory, path_address, path)) {
        return error;
    }
    if (path.full == L"NUL") {
        out.stat.mode = S_IFCHR_ | 0666;
        out.stat.rdev = NULL_DEVICE;
        out.stat.nlink = 1;
        out.stat.blksize = 4096;
        return 0;
    }
    bool follow = path.slash || !(flags & AT_SYMLINK_NOFOLLOW_);
    Handle h(open_existing(path.full, FILE_READ_ATTRIBUTES, follow));
    if (!h) return path_error(path.full, GetLastError());
    if (int64_t error = status_of(h.h, Kind::Disk, out)) return error;
    if (path.slash && (out.stat.mode & 0170000) != S_IFDIR_) return E_NOTDIR;
    return 0;
}

int64_t put_stat(const Status& status, uint64_t buffer) {
    if (!buffer) return E_FAULT;
    std::memcpy(reinterpret_cast<void*>(buffer), &status.stat, sizeof status.stat);
    return 0;
}

int64_t put_statx(const Status& status, uint64_t buffer) {
    if (!buffer) return E_FAULT;
    unsigned char out[256] = {};
    auto put = [&out](size_t at, uint64_t value, size_t size) { std::memcpy(out + at, &value, size); };
    auto time = [&put](size_t at, int64_t seconds, int64_t nanoseconds) {
        put(at, static_cast<uint64_t>(seconds), 8);
        put(at + 8, static_cast<uint64_t>(nanoseconds), 4);
    };
    const LinuxStat& s = status.stat;
    bool timed = s.ino != 0;
    put(0, timed ? 0xfff : 0x7ff, 4);
    put(4, s.blksize, 4);
    put(16, s.nlink, 4);
    put(28, s.mode, 2);
    put(32, s.ino, 8);
    put(40, s.size, 8);
    put(48, s.blocks, 8);
    time(64, s.atime, s.atime_ns);
    time(80, status.born.seconds, status.born.nanoseconds);
    time(96, s.ctime, s.ctime_ns);
    time(112, s.mtime, s.mtime_ns);
    put(128, s.rdev >> 8, 4);
    put(132, s.rdev & 0xff, 4);
    // Split so that std, which joins them as glibc does, gets the same number as from stat.
    put(136, (s.dev >> 8) & 0xfff, 4);
    put(140, (s.dev & 0xff) | ((s.dev >> 12) & ~0xffull), 4);
    std::memcpy(reinterpret_cast<void*>(buffer), out, sizeof out);
    return 0;
}

// ---- Opening

int64_t open_at(uint32_t directory, uint64_t path_address, uint32_t flags, uint32_t mode) {
    if (flags & O_TMPFILE_BIT) return E_OPNOTSUPP;
    if ((flags & O_ACCMODE_) == O_ACCMODE_) return E_INVAL;
    Path path;
    if (int64_t error = resolve(directory, path_address, path)) return error;

    bool creates = flags & O_CREAT_, exclusive = creates && (flags & O_EXCL_);
    uint32_t wanted = flags & O_ACCMODE_;
    DWORD access = wanted == 0 ? GENERIC_READ : wanted == O_WRONLY_ ? GENERIC_WRITE : GENERIC_READ | GENERIC_WRITE;
    bool truncates = (flags & O_TRUNC_) && !(flags & O_PATH_);
    if (truncates) access |= GENERIC_WRITE;
    if (flags & O_PATH_) access = FILE_READ_ATTRIBUTES;
    if (creates && ((flags & O_DIRECTORY_) || path.slash)) return E_ISDIR;

    if (path.full != L"NUL") {
        DWORD attributes = GetFileAttributesW(path.full.c_str());
        bool exists = attributes != INVALID_FILE_ATTRIBUTES;
        bool a_link = exists && (attributes & FILE_ATTRIBUTE_REPARSE_POINT);
        if (exists && exclusive) return E_EXIST;
        if (exists && (attributes & FILE_ATTRIBUTE_DIRECTORY) && !a_link &&
            (wanted != 0 || creates || truncates))
            return E_ISDIR;
        if (exists && !(attributes & FILE_ATTRIBUTE_DIRECTORY) && !a_link &&
            ((flags & O_DIRECTORY_) || path.slash))
            return E_NOTDIR;
    }

    bool nofollow = (flags & O_NOFOLLOW_) || exclusive;
    DWORD disposition = exclusive ? CREATE_NEW : creates ? OPEN_ALWAYS : OPEN_EXISTING;
    DWORD attributes = creates && !(mode & 0200) ? FILE_ATTRIBUTE_READONLY : FILE_ATTRIBUTE_NORMAL;
    attributes |= FILE_FLAG_BACKUP_SEMANTICS;
    if (nofollow) attributes |= FILE_FLAG_OPEN_REPARSE_POINT;
    if (flags & O_DSYNC_) attributes |= FILE_FLAG_WRITE_THROUGH;

    Handle h(CreateFileW(path.full.c_str(), access, SHARE_ALL, nullptr, disposition, attributes, nullptr));
    DWORD outcome = GetLastError();
    if (!h) return path_error(path.full, outcome);
    if ((flags & O_NOFOLLOW_) && !(flags & O_PATH_) && is_link(h.h))
        return (flags & O_DIRECTORY_) ? E_NOTDIR : E_LOOP;

    Kind kind = kind_of(h.h);
    if (((flags & O_DIRECTORY_) || path.slash) && kind != Kind::Directory) return E_NOTDIR;
    if (truncates && kind == Kind::Disk && !(disposition != OPEN_EXISTING && outcome != ERROR_ALREADY_EXISTS)) {
        FILE_END_OF_FILE_INFO end{};
        if (!SetFileInformationByHandle(h.h, FileEndOfFileInfo, &end, sizeof end)) return last_errno();
    }

    auto file = std::make_shared<File>(h.h, false, kind, flags);
    file->owned = true;
    h.release();
    return table().add(std::move(file), (flags & O_CLOEXEC_) != 0);
}

// ---- Reading and writing. The caller holds `file.io` for a file on a disk.

OVERLAPPED at_offset(uint64_t offset) {
    OVERLAPPED it{};
    it.Offset = static_cast<DWORD>(offset);
    it.OffsetHigh = static_cast<DWORD>(offset >> 32);
    return it;
}

int64_t read_console(File& file, void* buffer, size_t size) {
    std::lock_guard<std::mutex> guard(file.input);
    if (file.typed.empty()) {
        wchar_t text[4096];
        DWORD count = 0;
        if (!ReadConsoleW(file.handle, text, 4095, &count, nullptr)) return last_errno();
        if (count > 0 && text[count - 1] >= 0xd800 && text[count - 1] < 0xdc00) {
            DWORD more = 0;
            if (ReadConsoleW(file.handle, text + count, 1, &more, nullptr)) count += more;
        }
        if (count == 0 || text[0] == 0x1a) return 0; // Ctrl+Z is the end of input
        std::string bytes = to_utf8(text, count);
        bytes.erase(std::remove(bytes.begin(), bytes.end(), '\r'), bytes.end());
        file.typed = std::move(bytes);
    }
    size_t count = std::min(size, file.typed.size());
    std::memcpy(buffer, file.typed.data(), count);
    file.typed.erase(0, count);
    return static_cast<int64_t>(count);
}

// How many bytes at the end begin a character that isn't complete.
size_t incomplete_tail(const std::string& text) {
    size_t size = text.size();
    for (size_t back = 1; back <= 3 && back <= size; back++) {
        unsigned char byte = static_cast<unsigned char>(text[size - back]);
        if ((byte & 0xc0) == 0x80) continue;
        size_t length = byte >= 0xf0 ? 4 : byte >= 0xe0 ? 3 : byte >= 0xc0 ? 2 : 1;
        return length > back ? back : 0;
    }
    return 0;
}

int64_t write_console(File& file, const void* buffer, size_t size) {
    std::lock_guard<std::mutex> guard(file.output);
    file.partial.append(static_cast<const char*>(buffer), size);
    size_t whole = file.partial.size() - incomplete_tail(file.partial);
    if (whole > 0) {
        int length = MultiByteToWideChar(CP_UTF8, 0, file.partial.data(), static_cast<int>(whole), nullptr, 0);
        std::wstring text(length, L'\0');
        MultiByteToWideChar(CP_UTF8, 0, file.partial.data(), static_cast<int>(whole), &text[0], length);
        file.partial.erase(0, whole);
        for (size_t done = 0; done < text.size();) {
            size_t part = std::min<size_t>(text.size() - done, 8192);
            if (done + part < text.size() && text[done + part - 1] >= 0xd800 && text[done + part - 1] < 0xdc00)
                part--;
            DWORD count = 0;
            if (!WriteConsoleW(file.handle, text.data() + done, static_cast<DWORD>(part), &count, nullptr))
                return last_errno();
            done += count;
        }
    }
    return static_cast<int64_t>(size);
}

int64_t read_once(File& file, void* buffer, size_t size, int64_t offset) {
    if (file.kind == Kind::Directory) return E_ISDIR;
    if (!file.inherited && ((file.flags & O_ACCMODE_) == O_WRONLY_ || (file.flags & O_PATH_))) return E_BADF;
    if (offset != CURRENT && file.kind != Kind::Disk) return E_SPIPE;
    if (size == 0) return 0;
    if (!buffer) return E_FAULT;
    DWORD wanted = static_cast<DWORD>(std::min<uint64_t>(size, MAX_TRANSFER));
    if (file.kind == Kind::Console) return read_console(file, buffer, wanted);

    LARGE_INTEGER saved{};
    OVERLAPPED position{};
    if (offset != CURRENT) {
        if (!SetFilePointerEx(file.handle, {}, &saved, FILE_CURRENT)) return last_errno();
        position = at_offset(static_cast<uint64_t>(offset));
    }
    DWORD count = 0;
    BOOL ok;
    do {
        ok = ReadFile(file.handle, buffer, wanted, &count, offset == CURRENT ? nullptr : &position);
        // A pipe's writer may write nothing, which isn't the end.
    } while (ok && count == 0 && file.kind == Kind::Pipe);
    DWORD error = ok ? 0 : GetLastError();
    if (offset != CURRENT) SetFilePointerEx(file.handle, saved, nullptr, FILE_BEGIN);

    if (ok || error == ERROR_MORE_DATA) return count;
    if (error == ERROR_HANDLE_EOF || error == ERROR_BROKEN_PIPE) return 0;
    if (error == ERROR_NO_DATA) return E_AGAIN;
    return error == ERROR_ACCESS_DENIED ? E_BADF : errno_of(error);
}

int64_t write_once(File& file, const void* buffer, size_t size, int64_t offset, bool append) {
    if (file.kind == Kind::Directory) return E_BADF;
    if (!file.inherited && ((file.flags & O_ACCMODE_) == 0 || (file.flags & O_PATH_))) return E_BADF;
    if (offset != CURRENT && file.kind != Kind::Disk) return E_SPIPE;
    if (size == 0) return 0;
    if (!buffer) return E_FAULT;
    DWORD wanted = static_cast<DWORD>(std::min<uint64_t>(size, MAX_TRANSFER));
    if (file.kind == Kind::Console) return write_console(file, buffer, wanted);

    bool to_end = file.kind == Kind::Disk && (append || (file.flags & O_APPEND_));
    LARGE_INTEGER saved{};
    OVERLAPPED position{};
    if (offset != CURRENT && !SetFilePointerEx(file.handle, {}, &saved, FILE_CURRENT)) return last_errno();
    if (to_end) position = at_offset(~0ull);
    else if (offset != CURRENT) position = at_offset(static_cast<uint64_t>(offset));

    DWORD count = 0;
    BOOL ok = WriteFile(file.handle, buffer, wanted, &count,
                        to_end || offset != CURRENT ? &position : nullptr);
    DWORD error = ok ? 0 : GetLastError();
    if (offset != CURRENT) SetFilePointerEx(file.handle, saved, nullptr, FILE_BEGIN);

    if (ok) return count;
    return error == ERROR_ACCESS_DENIED ? E_BADF : errno_of(error);
}

std::unique_lock<std::recursive_mutex> offset_lock(File& file) {
    // A pipe or a console may block for as long as it likes, so it is never locked.
    if (file.kind == Kind::Disk) return std::unique_lock<std::recursive_mutex>(file.io);
    return std::unique_lock<std::recursive_mutex>();
}

int64_t transfer(uint32_t fd, uint64_t buffer, uint64_t size, int64_t offset, bool writes) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    auto guard = offset_lock(*file);
    void* bytes = reinterpret_cast<void*>(buffer);
    return writes ? write_once(*file, bytes, size, offset, false) : read_once(*file, bytes, size, offset);
}

int64_t vectored(uint32_t fd, uint64_t address, uint64_t count, int64_t offset, bool writes, uint32_t rwf) {
    constexpr uint32_t HIPRI = 1, DSYNC = 2, SYNC = 4, APPEND = 0x10;
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (rwf & ~(HIPRI | DSYNC | SYNC | APPEND)) return E_OPNOTSUPP;
    if (count > 1024) return E_INVAL;
    const IoVec* parts = reinterpret_cast<const IoVec*>(address);
    if (count && !parts) return E_FAULT;
    uint64_t total = 0;
    for (uint64_t i = 0; i < count; i++) {
        if (parts[i].len > static_cast<uint64_t>(INT64_MAX) - total) return E_INVAL;
        total += parts[i].len;
    }

    auto guard = offset_lock(*file);
    bool append = writes && (rwf & APPEND);
    int64_t done = 0;

    // One write keeps the parts together in a pipe, as Linux does.
    if (writes && count > 1 && file->kind != Kind::Disk && total <= (1u << 20)) {
        std::string whole;
        whole.reserve(total);
        for (uint64_t i = 0; i < count; i++) {
            if (parts[i].len && !parts[i].base) return E_FAULT;
            whole.append(static_cast<const char*>(parts[i].base), parts[i].len);
        }
        return write_once(*file, whole.data(), whole.size(), offset, append);
    }

    if (count == 0) {
        return writes ? write_once(*file, nullptr, 0, offset, append) : read_once(*file, nullptr, 0, offset);
    }
    for (uint64_t i = 0; i < count; i++) {
        if (parts[i].len == 0 && total != 0) continue;
        int64_t at = offset == CURRENT ? CURRENT : offset + done;
        int64_t got = writes ? write_once(*file, parts[i].base, parts[i].len, at, append)
                             : read_once(*file, parts[i].base, parts[i].len, at);
        if (got < 0) return done ? done : got;
        done += got;
        if (static_cast<uint64_t>(got) < parts[i].len) break;
        // Another read might wait for data that the first one didn't need, unless a pipe has some.
        if (!writes && file->kind != Kind::Disk && total != static_cast<uint64_t>(done)) {
            DWORD ready = 0;
            if (file->kind != Kind::Pipe || !PeekNamedPipe(file->handle, nullptr, 0, nullptr, &ready, nullptr) ||
                !ready)
                break;
        }
    }
    if (writes && (rwf & (DSYNC | SYNC)) && file->kind == Kind::Disk && !FlushFileBuffers(file->handle))
        return last_errno();
    return done;
}

int64_t seek(uint32_t fd, int64_t offset, uint32_t whence) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (file->kind == Kind::Pipe || file->kind == Kind::Console) return E_SPIPE;
    if (file->kind == Kind::Character) return 0;
    if (whence > 2) return E_INVAL;
    std::lock_guard<std::recursive_mutex> guard(file->io);
    if (file->kind == Kind::Directory) {
        // Only a rewind, or asking where the cursor is.
        if (whence == 1 && offset == 0) return file->cookie;
        if (whence != 0 || offset != 0) return E_INVAL;
        file->entries.clear();
        file->next_entry = 0;
        file->restart = true;
        file->listed = false;
        file->cookie = 0;
        return 0;
    }
    LARGE_INTEGER distance, result;
    distance.QuadPart = offset;
    const DWORD methods[3] = {FILE_BEGIN, FILE_CURRENT, FILE_END};
    if (!SetFilePointerEx(file->handle, distance, &result, methods[whence])) return last_errno();
    return result.QuadPart;
}

// ---- Directories

int64_t read_batch(File& file) {
    std::vector<uint64_t> buffer(8192); // 64 KiB, aligned
    DWORD size = static_cast<DWORD>(buffer.size() * sizeof(uint64_t));
    auto kind = file.restart ? FileIdBothDirectoryRestartInfo : FileIdBothDirectoryInfo;
    if (!GetFileInformationByHandleEx(file.handle, kind, buffer.data(), size)) {
        DWORD error = GetLastError();
        if (error == ERROR_NO_MORE_FILES || error == ERROR_FILE_NOT_FOUND) {
            file.listed = true;
            return 0;
        }
        return errno_of(error);
    }
    file.restart = false;
    file.entries.clear();
    file.next_entry = 0;
    const unsigned char* at = reinterpret_cast<const unsigned char*>(buffer.data());
    for (;;) {
        const auto* info = reinterpret_cast<const FILE_ID_BOTH_DIR_INFO*>(at);
        uint8_t type = (info->FileAttributes & FILE_ATTRIBUTE_DIRECTORY) ? 4 : 8;
        // For a reparse point, EaSize is its tag.
        if ((info->FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
            (info->EaSize == IO_REPARSE_TAG_SYMLINK || info->EaSize == IO_REPARSE_TAG_MOUNT_POINT))
            type = 10;
        file.entries.push_back({static_cast<uint64_t>(info->FileId.QuadPart), type,
                                to_utf8(info->FileName, info->FileNameLength / sizeof(WCHAR))});
        if (!info->NextEntryOffset) break;
        at += info->NextEntryOffset;
    }
    return 0;
}

int64_t read_entries(uint32_t fd, uint64_t address, uint32_t size) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (file->kind != Kind::Directory) return E_NOTDIR;
    unsigned char* out = reinterpret_cast<unsigned char*>(address);
    if (!out) return E_FAULT;
    std::lock_guard<std::recursive_mutex> guard(file->io);
    size_t used = 0;
    for (;;) {
        if (file->next_entry >= file->entries.size()) {
            if (file->listed) break;
            if (int64_t error = read_batch(*file)) return used ? static_cast<int64_t>(used) : error;
            continue;
        }
        const Entry& entry = file->entries[file->next_entry];
        size_t length = (19 + entry.name.size() + 1 + 7) & ~size_t(7);
        if (used + length > size) {
            if (!used) return E_INVAL;
            break;
        }
        unsigned char* record = out + used;
        std::memset(record, 0, length);
        int64_t next = ++file->cookie;
        uint16_t short_length = static_cast<uint16_t>(length);
        std::memcpy(record, &entry.ino, 8);
        std::memcpy(record + 8, &next, 8);
        std::memcpy(record + 16, &short_length, 2);
        record[18] = entry.type;
        std::memcpy(record + 19, entry.name.data(), entry.name.size());
        used += length;
        file->next_entry++;
    }
    return static_cast<int64_t>(used);
}

// ---- Removing, renaming, making

// Windows holds its current directory open, so a program can't remove that one, which Linux allows.
// This leaves it, and keeps its name for relative paths, which then find nothing.
bool leave(const std::wstring& path) {
    std::lock_guard<std::mutex> guard(deep_lock);
    std::vector<wchar_t> name(32768);
    DWORD length = GetCurrentDirectoryW(static_cast<DWORD>(name.size()), name.data());
    std::wstring wanted = plain(path);
    if (!length || length >= name.size() || _wcsicmp(name.data(), wanted.c_str())) return false;
    size_t at = wanted.find_last_of(L'\\');
    if (at == std::wstring::npos || !SetCurrentDirectoryW(wanted.substr(0, at + 1).c_str())) return false;
    if (deep_directory.empty()) deep_directory = wanted;
    return true;
}

int64_t remove_at(uint32_t directory, uint64_t path_address, bool wants_directory) {
    Path path;
    if (int64_t error = resolve(directory, path_address, path)) return error;
    constexpr DWORD ACCESS = DELETE | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES;
    HANDLE opened = open_existing(path.full, ACCESS, false);
    if (opened == INVALID_HANDLE_VALUE) {
        DWORD error = GetLastError();
        if (!wants_directory || error != ERROR_SHARING_VIOLATION || !leave(path.full))
            return path_error(path.full, error);
        opened = open_existing(path.full, ACCESS, false);
    }
    Handle h(opened);
    if (!h) return path_error(path.full, GetLastError());
    FILE_BASIC_INFO basic;
    if (!GetFileInformationByHandleEx(h.h, FileBasicInfo, &basic, sizeof basic)) return last_errno();
    bool is_directory = (basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) && !is_link(h.h);
    if (wants_directory && !is_directory) return E_NOTDIR;
    if (!wants_directory && is_directory) return E_ISDIR;
    if (!wants_directory && path.slash) return E_NOTDIR;

    // The name goes at once, even while the file is open.
    FILE_DISPOSITION_INFO_EX posix{};
    posix.Flags = FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS |
                  FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE;
    if (SetFileInformationByHandle(h.h, FileDispositionInfoEx, &posix, sizeof posix)) return 0;
    DWORD error = GetLastError();
    if (error != ERROR_INVALID_PARAMETER && error != ERROR_NOT_SUPPORTED && error != ERROR_INVALID_FUNCTION)
        return errno_of(error);

    // A file system without those semantics, such as FAT.
    DWORD attributes = basic.FileAttributes;
    if (attributes & FILE_ATTRIBUTE_READONLY) {
        FILE_BASIC_INFO writable{};
        writable.FileAttributes = (attributes & ~FILE_ATTRIBUTE_READONLY) | FILE_ATTRIBUTE_NORMAL;
        SetFileInformationByHandle(h.h, FileBasicInfo, &writable, sizeof writable);
    }
    FILE_DISPOSITION_INFO legacy{TRUE};
    if (!SetFileInformationByHandle(h.h, FileDispositionInfo, &legacy, sizeof legacy)) return last_errno();
    return 0;
}

int64_t rename_at(uint32_t from_directory, uint64_t from_address, uint32_t to_directory, uint64_t to_address,
                  uint32_t flags) {
    constexpr uint32_t NOREPLACE = 1;
    if (flags & ~NOREPLACE) return E_INVAL; // no exchange or whiteout
    Path from, to;
    if (int64_t error = resolve(from_directory, from_address, from)) return error;
    if (int64_t error = resolve(to_directory, to_address, to)) return error;

    Handle h(open_existing(from.full, DELETE | FILE_READ_ATTRIBUTES, false));
    if (!h) return path_error(from.full, GetLastError());
    FILE_BASIC_INFO basic;
    if (!GetFileInformationByHandleEx(h.h, FileBasicInfo, &basic, sizeof basic)) return last_errno();
    bool is_directory = (basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) && !is_link(h.h);
    if (!is_directory && (from.slash || to.slash)) return E_NOTDIR;
    if (is_directory && to.full.size() > from.full.size() && to.full[from.full.size()] == L'\\' &&
        !_wcsnicmp(to.full.c_str(), from.full.c_str(), from.full.size()))
        return E_INVAL; // into itself

    DWORD target = GetFileAttributesW(to.full.c_str());
    bool replaces_directory = false;
    if (target != INVALID_FILE_ATTRIBUTES) {
        if (flags & NOREPLACE) return E_EXIST;
        bool target_directory =
            (target & FILE_ATTRIBUTE_DIRECTORY) && !(target & FILE_ATTRIBUTE_REPARSE_POINT);
        if (target_directory && !is_directory) return E_ISDIR;
        if (!target_directory && is_directory) return E_NOTDIR;
        replaces_directory = target_directory && _wcsicmp(to.full.c_str(), from.full.c_str()) != 0;
    }
    // Windows can't rename onto a directory, so an empty one goes first, which isn't atomic.
    if (replaces_directory && !RemoveDirectoryW(to.full.c_str())) return last_errno();

    size_t bytes = to.full.size() * sizeof(WCHAR);
    std::vector<uint64_t> buffer((sizeof(FILE_RENAME_INFO) + bytes) / 8 + 2);
    auto* info = reinterpret_cast<FILE_RENAME_INFO*>(buffer.data());
    info->Flags = (flags & NOREPLACE)
                      ? 0
                      : FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS |
                            FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE;
    info->RootDirectory = nullptr;
    info->FileNameLength = static_cast<DWORD>(bytes);
    std::memcpy(info->FileName, to.full.c_str(), bytes + sizeof(WCHAR));
    DWORD size = static_cast<DWORD>(buffer.size() * 8);
    if (SetFileInformationByHandle(h.h, FileRenameInfoEx, info, size)) return 0;
    DWORD error = GetLastError();
    if (error == ERROR_INVALID_PARAMETER || error == ERROR_NOT_SUPPORTED || error == ERROR_INVALID_FUNCTION) {
        CloseHandle(h.release());
        DWORD how = (flags & NOREPLACE) ? 0 : MOVEFILE_REPLACE_EXISTING;
        if (MoveFileExW(from.full.c_str(), to.full.c_str(), how)) return 0;
        error = GetLastError();
    }
    return path_error(to.full, error);
}

int64_t make_directory(uint32_t directory, uint64_t path_address) {
    Path path;
    if (int64_t error = resolve(directory, path_address, path)) return error;
    if (CreateDirectoryW(path.full.c_str(), nullptr)) return 0;
    DWORD error = GetLastError();
    // The root of a drive answers that access is denied.
    if (GetFileAttributesW(path.full.c_str()) != INVALID_FILE_ATTRIBUTES) return E_EXIST;
    return path_error(path.full, error);
}

int64_t set_mode(HANDLE h, uint32_t mode) {
    FILE_BASIC_INFO basic;
    if (!GetFileInformationByHandleEx(h, FileBasicInfo, &basic, sizeof basic)) return last_errno();
    if (basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) return 0;
    FILE_BASIC_INFO change{};
    change.FileAttributes = basic.FileAttributes & ~(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_NORMAL);
    if (!(mode & 0222)) change.FileAttributes |= FILE_ATTRIBUTE_READONLY;
    if (!change.FileAttributes) change.FileAttributes = FILE_ATTRIBUTE_NORMAL;
    if (!SetFileInformationByHandle(h, FileBasicInfo, &change, sizeof change)) return last_errno();
    return 0;
}

int64_t change_mode_at(uint32_t directory, uint64_t path_address, uint32_t mode) {
    Path path;
    if (int64_t error = resolve(directory, path_address, path)) return error;
    Handle h(open_existing(path.full, FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES, true));
    if (!h) return path_error(path.full, GetLastError());
    return set_mode(h.h, mode);
}

// A descriptor may lack a right that Linux doesn't ask for, so the file is opened again.
int64_t change_mode(uint32_t fd, uint32_t mode) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (file->kind != Kind::Disk && file->kind != Kind::Directory) return 0;
    Handle again(ReOpenFile(file->handle, FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES, SHARE_ALL,
                            FILE_FLAG_BACKUP_SEMANTICS));
    if (!again) return last_errno();
    return set_mode(again.h, mode);
}

int64_t set_times(uint32_t directory, uint64_t path_address, uint64_t times_address, uint32_t flags) {
    const char* text = reinterpret_cast<const char*>(path_address);
    Handle opened(INVALID_HANDLE_VALUE);
    if (!text || (!*text && (flags & AT_EMPTY_PATH_))) {
        FilePtr file = table().get(directory);
        if (!file) return E_BADF;
        opened.h = ReOpenFile(file->handle, FILE_WRITE_ATTRIBUTES, SHARE_ALL, FILE_FLAG_BACKUP_SEMANTICS);
        if (!opened) return last_errno();
    } else {
        Path path;
        if (int64_t error = resolve(directory, path_address, path)) return error;
        opened.h = open_existing(path.full, FILE_WRITE_ATTRIBUTES, !(flags & AT_SYMLINK_NOFOLLOW_));
        if (!opened) return path_error(path.full, GetLastError());
    }

    constexpr int64_t NOW = 0x3fffffff, OMIT = 0x3ffffffe;
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    int64_t current = (static_cast<int64_t>(now.dwHighDateTime) << 32) | now.dwLowDateTime;
    const LinuxTime* times = reinterpret_cast<const LinuxTime*>(times_address);
    int64_t ticks[2];
    for (int i = 0; i < 2; i++) {
        if (!times || times[i].nanoseconds == NOW) ticks[i] = current;
        else if (times[i].nanoseconds == OMIT) ticks[i] = 0; // unchanged
        else {
            if (times[i].nanoseconds < 0 || times[i].nanoseconds > 999999999) return E_INVAL;
            if (times[i].seconds < -11644473599LL || times[i].seconds > 910000000000LL) return E_INVAL;
            ticks[i] = times[i].seconds * 10000000 + times[i].nanoseconds / 100 + 116444736000000000LL;
        }
    }
    FILE_BASIC_INFO change{};
    change.LastAccessTime.QuadPart = ticks[0];
    change.LastWriteTime.QuadPart = ticks[1];
    if (!SetFileInformationByHandle(opened.h, FileBasicInfo, &change, sizeof change)) return last_errno();
    return 0;
}

int64_t access_at(uint32_t directory, uint64_t path_address, uint32_t mode, uint32_t flags) {
    Status status;
    if (int64_t error = status_at(directory, path_address, flags, status)) return error;
    if ((mode & 2) && !(status.stat.mode & 0222)) return E_ACCES;
    if ((mode & 1) && !(status.stat.mode & 0111)) return E_ACCES;
    return 0;
}

int64_t read_link_at(uint32_t directory, uint64_t path_address, uint64_t buffer, uint32_t size) {
    if (!size) return E_INVAL;
    if (!buffer) return E_FAULT;
    const char* text = reinterpret_cast<const char*>(path_address);
    std::string target;
    if (text && !std::strcmp(text, "/proc/self/exe")) {
        std::vector<wchar_t> name(32768);
        DWORD length = GetModuleFileNameW(nullptr, name.data(), static_cast<DWORD>(name.size()));
        if (!length) return last_errno();
        target = to_linux(std::wstring(name.data(), length));
    } else {
        Path path;
        if (int64_t error = resolve(directory, path_address, path)) return error;
        Handle h(open_existing(path.full, FILE_READ_ATTRIBUTES, false));
        if (!h) return path_error(path.full, GetLastError());
        if (!is_link(h.h)) return E_INVAL;
        if (int64_t error = link_target(h.h, target)) return error;
    }
    size_t count = std::min<size_t>(size, target.size());
    std::memcpy(reinterpret_cast<void*>(buffer), target.data(), count);
    return static_cast<int64_t>(count);
}

int64_t symbolic_link(uint64_t target_address, uint32_t directory, uint64_t link_address) {
    std::wstring target;
    if (int64_t error = read_string(target_address, target)) return error;
    if (target.empty()) return E_NOENT;
    bool absolute = target[0] == L'/';
    std::replace(target.begin(), target.end(), L'/', L'\\');
    if (absolute) target = from_linux(std::move(target));
    Path link;
    if (int64_t error = resolve(directory, link_address, link)) return error;
    if (GetFileAttributesW(link.full.c_str()) != INVALID_FILE_ATTRIBUTES) return E_EXIST;

    // Windows has to be told whether the target is a directory.
    std::wstring seen = target;
    if (!(target[0] == L'\\' || (target.size() >= 2 && target[1] == L':')))
        seen = link.full.substr(0, link.full.find_last_of(L'\\') + 1) + target;
    DWORD attributes = GetFileAttributesW(seen.c_str());
    DWORD flags = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE;
    if (attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY))
        flags |= SYMBOLIC_LINK_FLAG_DIRECTORY;
    if (CreateSymbolicLinkW(link.full.c_str(), target.c_str(), flags)) return 0;
    return path_error(link.full, GetLastError());
}

int64_t hard_link(uint32_t from_directory, uint64_t from_address, uint32_t to_directory, uint64_t to_address) {
    Path from, to;
    if (int64_t error = resolve(from_directory, from_address, from)) return error;
    if (int64_t error = resolve(to_directory, to_address, to)) return error;
    DWORD attributes = GetFileAttributesW(from.full.c_str());
    if (attributes == INVALID_FILE_ATTRIBUTES) return path_error(from.full, GetLastError());
    if (attributes & FILE_ATTRIBUTE_DIRECTORY) return E_PERM;
    if (CreateHardLinkW(to.full.c_str(), from.full.c_str(), nullptr)) return 0;
    return path_error(to.full, GetLastError());
}

int64_t truncate_handle(HANDLE h, int64_t size) {
    FILE_END_OF_FILE_INFO end{};
    end.EndOfFile.QuadPart = size;
    if (!SetFileInformationByHandle(h, FileEndOfFileInfo, &end, sizeof end)) return last_errno();
    return 0;
}

int64_t synchronize(uint32_t fd) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (file->kind == Kind::Directory) return 0;
    if (file->kind != Kind::Disk) return E_INVAL;
    if (FlushFileBuffers(file->handle)) return 0;
    DWORD error = GetLastError();
    if (error != ERROR_ACCESS_DENIED) return errno_of(error);
    // Linux also syncs a file that is open only to read. A file that is read only has nothing to flush.
    Handle again(ReOpenFile(file->handle, GENERIC_WRITE, SHARE_ALL, 0));
    if (!again) return 0;
    return FlushFileBuffers(again.h) ? 0 : last_errno();
}

int64_t advisory_lock(uint32_t fd, uint32_t operation) {
    constexpr uint32_t SHARED = 1, EXCLUSIVE = 2, NONBLOCKING = 4, UNLOCK = 8;
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (file->kind != Kind::Disk) return E_INVAL;
    uint32_t kind = operation & ~NONBLOCKING;
    if (kind != SHARED && kind != EXCLUSIVE && kind != UNLOCK) return E_INVAL;
    std::lock_guard<std::mutex> guard(file->locking);
    // Windows's locks stop reads and writes, so this one lies far past the end of any file.
    OVERLAPPED position = at_offset(0x7fffffffffff0000ull);
    if (file->locked) {
        UnlockFileEx(file->handle, 0, 1, 0, &position);
        file->locked = false;
    }
    if (kind == UNLOCK) return 0;
    DWORD flags = (kind == EXCLUSIVE ? LOCKFILE_EXCLUSIVE_LOCK : 0) |
                  ((operation & NONBLOCKING) ? LOCKFILE_FAIL_IMMEDIATELY : 0);
    position = at_offset(0x7fffffffffff0000ull);
    if (!LockFileEx(file->handle, flags, 0, 1, 0, &position)) {
        DWORD error = GetLastError();
        return error == ERROR_LOCK_VIOLATION || error == ERROR_IO_PENDING ? E_AGAIN : errno_of(error);
    }
    file->locked = true;
    return 0;
}

// ---- Descriptors

int64_t close_descriptor(uint32_t fd) {
    FilePtr file; // closed after the table is free
    {
        Table& t = table();
        std::lock_guard<std::mutex> guard(t.mutex);
        if (fd >= t.slots.size() || !t.slots[fd].file) return E_BADF;
        file = std::move(t.slots[fd].file);
        t.slots[fd] = Slot{};
    }
    return 0;
}

int64_t duplicate(uint32_t fd, uint32_t first, bool cloexec) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    return table().add(std::move(file), cloexec, first);
}

int64_t duplicate_to(uint32_t from, uint32_t to, bool cloexec) {
    FilePtr replaced; // closed after the table is free
    Table& t = table();
    std::lock_guard<std::mutex> guard(t.mutex);
    if (from >= t.slots.size() || !t.slots[from].file || to >= MAX_FDS) return E_BADF;
    if (from == to) return to;
    FilePtr file = t.slots[from].file;
    if (to >= t.slots.size()) t.slots.resize(to + 1);
    replaced = std::move(t.slots[to].file);
    t.slots[to] = Slot{std::move(file), cloexec};
    return to;
}

int64_t control(uint32_t fd, uint32_t command, uint64_t argument) {
    switch (command) {
    case 0: return duplicate(fd, static_cast<uint32_t>(argument), false);
    case 1030: return duplicate(fd, static_cast<uint32_t>(argument), true);
    }
    Table& t = table();
    std::lock_guard<std::mutex> guard(t.mutex);
    if (fd >= t.slots.size() || !t.slots[fd].file) return E_BADF;
    Slot& slot = t.slots[fd];
    switch (command) {
    case 1: return slot.cloexec ? 1 : 0;
    case 2: slot.cloexec = argument & 1; return 0;
    case 3: return slot.file->flags & (O_ACCMODE_ | O_APPEND_ | O_NONBLOCK_ | O_DSYNC_);
    case 4:
        slot.file->flags = (slot.file->flags & ~(O_APPEND_ | O_NONBLOCK_)) |
                           (static_cast<uint32_t>(argument) & (O_APPEND_ | O_NONBLOCK_));
        return 0;
    default: return E_NOSYS; // record locks, seals and pipe sizes
    }
}

int64_t terminal(uint32_t fd, uint32_t request, uint64_t address) {
    FilePtr file = table().get(fd);
    if (!file) return E_BADF;
    if (request == 0x5401) { // TCGETS: whether it is a terminal
        if (file->kind != Kind::Console) return E_NOTTY;
        if (!address) return E_FAULT;
        std::memset(reinterpret_cast<void*>(address), 0, 36);
        return 0;
    }
    if (request == 0x5413) { // TIOCGWINSZ
        if (file->kind != Kind::Console) return E_NOTTY;
        if (!address) return E_FAULT;
        CONSOLE_SCREEN_BUFFER_INFO info;
        if (!GetConsoleScreenBufferInfo(file->handle, &info)) return E_NOTTY;
        uint16_t size[4] = {static_cast<uint16_t>(info.srWindow.Bottom - info.srWindow.Top + 1),
                            static_cast<uint16_t>(info.srWindow.Right - info.srWindow.Left + 1), 0, 0};
        std::memcpy(reinterpret_cast<void*>(address), size, sizeof size);
        return 0;
    }
    return E_NOSYS;
}

int64_t make_pipe(uint64_t address, uint32_t flags) {
    if (!address) return E_FAULT;
    if (flags & ~(O_CLOEXEC_ | O_NONBLOCK_)) return E_INVAL;
    if (flags & O_NONBLOCK_) return E_OPNOTSUPP;
    HANDLE read_end, write_end;
    if (!CreatePipe(&read_end, &write_end, nullptr, 65536)) return last_errno();
    Handle reader(read_end), writer(write_end);
    auto first = std::make_shared<File>(reader.h, false, Kind::Pipe, 0);
    auto second = std::make_shared<File>(writer.h, false, Kind::Pipe, O_WRONLY_);
    first->owned = second->owned = true;
    reader.release();
    writer.release();
    int64_t in = table().add(std::move(first), flags & O_CLOEXEC_);
    if (in < 0) return in;
    int64_t out = table().add(std::move(second), flags & O_CLOEXEC_);
    if (out < 0) {
        close_descriptor(static_cast<uint32_t>(in));
        return out;
    }
    int32_t both[2] = {static_cast<int32_t>(in), static_cast<int32_t>(out)};
    std::memcpy(reinterpret_cast<void*>(address), both, sizeof both);
    return 0;
}

// ---- The current directory

int64_t current_directory(uint64_t buffer, uint64_t size) {
    std::vector<wchar_t> name(32768);
    DWORD length = GetCurrentDirectoryW(static_cast<DWORD>(name.size()), name.data());
    if (!length || length >= name.size()) return last_errno();
    std::string path = to_linux(std::wstring(name.data(), length));
    {
        std::lock_guard<std::mutex> guard(deep_lock);
        if (!deep_directory.empty()) path = to_linux(deep_directory);
    }
    if (path.size() + 1 > size) return E_RANGE;
    if (!buffer) return E_FAULT;
    std::memcpy(reinterpret_cast<void*>(buffer), path.c_str(), path.size() + 1);
    return static_cast<int64_t>(path.size() + 1);
}

int64_t change_directory(const std::wstring& path) {
    std::lock_guard<std::mutex> guard(deep_lock);
    if (SetCurrentDirectoryW(path.c_str())) {
        deep_directory.clear();
        return 0;
    }
    DWORD error = GetLastError();
    DWORD attributes = GetFileAttributesW(path.c_str());
    if (attributes == INVALID_FILE_ATTRIBUTES || !(attributes & FILE_ATTRIBUTE_DIRECTORY) ||
        path.size() < MAX_PATH - 8)
        return path_error(path, error);
    deep_directory = plain(path);
    return 0;
}

// Every file's owner and group are shown as 0, so a file can only be given to those.
int64_t change_owner(uint32_t user, uint32_t group) {
    return (user + 1 <= 1 && group + 1 <= 1) ? 0 : E_PERM;
}

int64_t change_owner_at(uint32_t directory, uint64_t path, uint32_t user, uint32_t group, uint32_t flags) {
    if (flags & ~(AT_SYMLINK_NOFOLLOW_ | AT_EMPTY_PATH_)) return E_INVAL;
    Status status;
    if (int64_t error = status_at(directory, path, flags, status)) return error;
    return change_owner(user, group);
}

// ---- The calls

int64_t dispatch(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    // A `u32` argument's register may have anything in its upper half.
    const uint32_t a32 = static_cast<uint32_t>(a), b32 = static_cast<uint32_t>(b),
                   c32 = static_cast<uint32_t>(c), d32 = static_cast<uint32_t>(d),
                   e32 = static_cast<uint32_t>(e), f32 = static_cast<uint32_t>(f);
    const int64_t fourth = static_cast<int64_t>(d);

    switch (number) {
    case 0: return transfer(a32, b, c, CURRENT, false);
    case 1: return transfer(a32, b, c, CURRENT, true);
    case 2: return open_at(AT_FDCWD_, a, b32, c32);
    case 3: return close_descriptor(a32);
    case 4:
    case 6: {
        Status status;
        if (int64_t error = status_at(AT_FDCWD_, a, number == 6 ? AT_SYMLINK_NOFOLLOW_ : 0, status)) return error;
        return put_stat(status, b);
    }
    case 5: {
        FilePtr file = table().get(a32);
        if (!file) return E_BADF;
        Status status;
        if (int64_t error = status_of(file->handle, file->kind, status)) return error;
        return put_stat(status, b);
    }
    case 8: return seek(a32, static_cast<int64_t>(b), c32);
    case 16: return terminal(a32, b32, c);
    case 17:
    case 18:
        if (fourth < 0) return E_INVAL;
        return transfer(a32, b, c, fourth, number == 18);
    case 19:
    case 20: return vectored(a32, b, c, CURRENT, number == 20, 0);
    case 21: return access_at(AT_FDCWD_, a, b32, 0);
    case 22: return make_pipe(a, 0);
    case 32: return duplicate(a32, 0, false);
    case 33: return duplicate_to(a32, b32, false);
    case 72: return control(a32, b32, c);
    case 73: return advisory_lock(a32, b32);
    case 74:
    case 75: return synchronize(a32);
    case 76: {
        if (static_cast<int64_t>(b) < 0) return E_INVAL;
        Path path;
        if (int64_t error = resolve(AT_FDCWD_, a, path)) return error;
        Handle h(open_existing(path.full, GENERIC_WRITE, true));
        if (!h) return path_error(path.full, GetLastError());
        return truncate_handle(h.h, static_cast<int64_t>(b));
    }
    case 77: {
        FilePtr file = table().get(a32);
        if (!file) return E_BADF;
        if (file->kind != Kind::Disk || (!file->inherited && (file->flags & O_ACCMODE_) == 0) ||
            static_cast<int64_t>(b) < 0)
            return E_INVAL;
        std::lock_guard<std::recursive_mutex> guard(file->io);
        return truncate_handle(file->handle, static_cast<int64_t>(b));
    }
    case 79: return current_directory(a, b);
    case 80: {
        Path path;
        if (int64_t error = resolve(AT_FDCWD_, a, path)) return error;
        return change_directory(path.full);
    }
    case 81: {
        FilePtr file = table().get(a32);
        if (!file) return E_BADF;
        if (file->kind != Kind::Directory) return E_NOTDIR;
        std::wstring path;
        if (int64_t error = final_path(file->handle, path)) return error;
        return change_directory(path);
    }
    case 82: return rename_at(AT_FDCWD_, a, AT_FDCWD_, b, 0);
    case 83: return make_directory(AT_FDCWD_, a);
    case 84: return remove_at(AT_FDCWD_, a, true);
    case 86: return hard_link(AT_FDCWD_, a, AT_FDCWD_, b);
    case 87: return remove_at(AT_FDCWD_, a, false);
    case 88: return symbolic_link(a, AT_FDCWD_, b);
    case 89: return read_link_at(AT_FDCWD_, a, b, c32);
    case 90: return change_mode_at(AT_FDCWD_, a, b32);
    case 91: return change_mode(a32, b32);
    case 92: return change_owner_at(AT_FDCWD_, a, b32, c32, 0);
    case 93: return table().get(a32) ? change_owner(b32, c32) : E_BADF;
    case 94: return change_owner_at(AT_FDCWD_, a, b32, c32, AT_SYMLINK_NOFOLLOW_);
    case 217: return read_entries(a32, b, c32);
    case 257: return open_at(a32, b, c32, d32);
    case 258: return make_directory(a32, b);
    case 260: return change_owner_at(a32, b, c32, d32, e32);
    case 262: {
        Status status;
        if (int64_t error = status_at(a32, b, d32, status)) return error;
        return put_stat(status, c);
    }
    case 263:
        if (c32 & ~AT_REMOVEDIR_) return E_INVAL;
        return remove_at(a32, b, (c32 & AT_REMOVEDIR_) != 0);
    case 264: return rename_at(a32, b, c32, d, 0);
    case 265: {
        if (e32 & ~AT_SYMLINK_FOLLOW_) return E_INVAL;
        return hard_link(a32, b, c32, d);
    }
    case 266: return symbolic_link(a, b32, c);
    case 267: return read_link_at(a32, b, c, d32);
    case 268: return change_mode_at(a32, b, c32);
    case 269: return access_at(a32, b, c32, 0);
    case 280: return set_times(a32, b, c, d32);
    case 292:
        if (a32 == b32 || (c32 & ~O_CLOEXEC_)) return E_INVAL;
        return duplicate_to(a32, b32, (c32 & O_CLOEXEC_) != 0);
    case 293: return make_pipe(a, b32);
    case 295:
    case 296:
        if (fourth < 0) return E_INVAL;
        return vectored(a32, b, c, fourth, number == 296, 0);
    case 316: return rename_at(a32, b, c32, d, e32);
    case 327:
    case 328: {
        // An offset of -1 is the file's own.
        if (fourth < CURRENT) return E_INVAL;
        return vectored(a32, b, c, fourth, number == 328, f32);
    }
    case 332: {
        Status status;
        if (int64_t error = status_at(a32, b, c32, status)) return error;
        return put_statx(status, e);
    }
    case 439: return access_at(a32, b, c32, d32);
    case 452: return change_mode_at(a32, b, c32);
    default: return E_NOSYS;
    }
}

} // namespace

extern "C" int64_t win_io(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e,
                          uint64_t f) noexcept {
    try {
        return dispatch(number, a, b, c, d, e, f);
    } catch (const std::bad_alloc&) {
        return E_NOMEM;
    } catch (...) {
        return E_IO;
    }
}
