// Linux x86-64 memory, futex, time, randomness and CPU calls, as Rattle's runtime and std make
// them, on Win32.
//
// win_memory(number, a..f): `number` is the Linux x86-64 system call number, a..f are its
// arguments in Linux order. The result is the call's result, or -errno. -38 (ENOSYS) means that
// this module doesn't handle the call, or that form of it.
//
// Memory: only private anonymous read/write mappings, never executable. Most are one reservation
// each, committed in full (so a refusal is an error here and not a fault later). Unmapped pages are
// decommitted, and the reservation is released once none of it is committed. Large mappings reserve
// more address space than they commit, so that mremap can often grow in place.
//
// Rattle's optimizer maps gigabytes of zeros and touches few of them, which costs nothing on Linux.
// Windows would charge all of it against the machine's memory and page file. It can't be committed
// on a first fault by an exception handler either, since Windows writes the exception's record over
// the 128 bytes below rsp that Rattle's code uses. So a mapping from SPARSE_FROM on is a view of a
// sparse temporary file, which the kernel itself fills with zeros on demand. No other process can
// open the file, and it is deleted with the last view. Its pages may reach the disk, as a page
// file's do, and a full disk shows as a fault. Where such a file can't be made, memory is committed.
//
// No dynamic initialisation is needed, and no frame here is large enough to need __chkstk.
//
// Build: cl /std:c++17 /EHsc /MT /c win_memory.cpp
// Link:  kernel32.lib synchronization.lib bcrypt.lib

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
#include <bcrypt.h>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <iterator>
#include <map>
#include <new>
#include <utility>

#pragma comment(lib, "synchronization.lib")
#pragma comment(lib, "bcrypt.lib")

#ifndef CREATE_WAITABLE_TIMER_HIGH_RESOLUTION
#define CREATE_WAITABLE_TIMER_HIGH_RESOLUTION 0x00000002
#endif

extern "C" int64_t win_memory(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d,
                              uint64_t e, uint64_t f) noexcept;

namespace {

enum : int64_t {
    E_NOMEM = -12, E_FAULT = -14, E_BUSY = -16, E_AGAIN = -11, E_INVAL = -22, E_IO = -5,
    E_NOSYS = -38, E_TIMEDOUT = -110,
};

// ---- Memory

constexpr uint64_t PAGE = 4096;
constexpr uint64_t HUGE_PAGE = 0x200000;       // Rattle's heap wants its segments aligned to this
constexpr uint64_t ADDRESS_SPACE = 1ull << 47;
constexpr uint64_t ROOMY_FROM = 0x80000;       // the heap's mapping unit
constexpr uint64_t MOST_SPARE = 1ull << 30;
constexpr uint64_t MOVE_CHUNK = 0x100000;

constexpr uint32_t PROT_READ_WRITE_ = 3;
constexpr uint32_t MAP_PRIVATE_ = 0x02, MAP_TYPE_ = 0x0f, MAP_ANONYMOUS_ = 0x20,
    MAP_NORESERVE_ = 0x4000, MAP_POPULATE_ = 0x8000, MAP_STACK_ = 0x20000;
constexpr uint32_t MREMAP_MAYMOVE_ = 1;

constexpr uint64_t SPARSE_FROM = 64ull << 20;

struct Region {
    uint64_t size; // all that is reserved
    // Only for a view of a file, whose pages all look committed to Windows: the start and end of
    // each mapped part, and the end of what was ever mapped. Above that, pages are still zeros.
    bool sparse = false;
    std::map<uint64_t, uint64_t> parts = {};
    uint64_t used_end = 0;
};
using Regions = std::map<uint64_t, Region>;

SRWLOCK regions_lock = SRWLOCK_INIT;
// By base. It is made on first use and never destroyed.
Regions* regions = nullptr;

struct Exclusive {
    SRWLOCK& lock;
    explicit Exclusive(SRWLOCK& it) : lock(it) { AcquireSRWLockExclusive(&lock); }
    ~Exclusive() { ReleaseSRWLockExclusive(&lock); }
    Exclusive(const Exclusive&) = delete;
    Exclusive& operator=(const Exclusive&) = delete;
};

struct Shared {
    SRWLOCK& lock;
    explicit Shared(SRWLOCK& it) : lock(it) { AcquireSRWLockShared(&lock); }
    ~Shared() { ReleaseSRWLockShared(&lock); }
    Shared(const Shared&) = delete;
    Shared& operator=(const Shared&) = delete;
};

void* pointer(uint64_t address) { return reinterpret_cast<void*>(address); }

uint64_t round_up(uint64_t value, uint64_t unit) { return (value + unit - 1) & ~(unit - 1); }

// A thread can't take away the stack it runs on, which Linux allows.
bool holds_this_stack(uint64_t start, uint64_t end) {
    volatile char here = 0;
    uint64_t at = reinterpret_cast<uint64_t>(&here);
    return start < at + 256 && end > at - 0x4000;
}

// The pages from `at` that are alike, cut off at `end`.
bool query(uint64_t at, uint64_t end, MEMORY_BASIC_INFORMATION& info, uint64_t& next) {
    if (!VirtualQuery(pointer(at), &info, sizeof info)) return false;
    next = std::min(end, reinterpret_cast<uint64_t>(info.BaseAddress) + info.RegionSize);
    return next > at;
}

bool is_all(uint64_t start, uint64_t end, DWORD state) {
    while (start < end) {
        MEMORY_BASIC_INFORMATION info;
        uint64_t next;
        if (!query(start, end, info, next) || info.State != state) return false;
        start = next;
    }
    return true;
}

using VirtualAlloc2Function = PVOID(WINAPI*)(HANDLE, PVOID, SIZE_T, ULONG, ULONG,
                                             MEM_EXTENDED_PARAMETER*, ULONG);

using MapViewOfFile3Function = PVOID(WINAPI*)(HANDLE, HANDLE, PVOID, ULONG64, SIZE_T, ULONG, ULONG,
                                              MEM_EXTENDED_PARAMETER*, ULONG);
using UnmapViewOfFile2Function = BOOL(WINAPI*)(HANDLE, PVOID, ULONG);

// From Windows 10 1803 on.
template <class F> F optional(const char* name) {
    HMODULE base = GetModuleHandleW(L"kernelbase.dll");
    return base ? reinterpret_cast<F>(reinterpret_cast<void*>(GetProcAddress(base, name))) : nullptr;
}

// Reserves at a huge page's boundary, or gives 0.
uint64_t reserve_aligned(uint64_t bytes, ULONG more_flags) {
    auto allocate = optional<VirtualAlloc2Function>("VirtualAlloc2");
    if (!allocate) return 0;
    MEM_ADDRESS_REQUIREMENTS requirements = {};
    requirements.Alignment = HUGE_PAGE;
    MEM_EXTENDED_PARAMETER parameter = {};
    parameter.Type = MemExtendedParameterAddressRequirements;
    parameter.Pointer = &requirements;
    return reinterpret_cast<uint64_t>(allocate(nullptr, nullptr, bytes, MEM_RESERVE | more_flags,
                                               PAGE_NOACCESS, &parameter, 1));
}

// Reserves, aligned to a huge page if asked and Windows can.
uint64_t reserve(uint64_t bytes, bool huge_aligned) {
    uint64_t at = huge_aligned ? reserve_aligned(bytes, 0) : 0;
    return at ? at : reinterpret_cast<uint64_t>(VirtualAlloc(nullptr, bytes, MEM_RESERVE, PAGE_NOACCESS));
}

void release(uint64_t base, bool sparse = false) {
    if (sparse) UnmapViewOfFile(pointer(base));
    else VirtualFree(pointer(base), 0, MEM_RELEASE);
}

bool record(uint64_t base, Region region) {
    try {
        Exclusive guard(regions_lock);
        if (!regions) regions = new Regions;
        regions->emplace(base, std::move(region));
        return true;
    } catch (const std::bad_alloc&) {
        return false;
    }
}

// ---- Views of sparse files

volatile LONG files_made = 0;

// A section of zeros that takes neither memory nor disk space yet. Null if it can't be made.
HANDLE zeros(uint64_t bytes) {
    wchar_t path[MAX_PATH + 64];
    DWORD length = GetTempPathW(MAX_PATH + 1, path);
    if (!length || length > MAX_PATH) return nullptr;
    LARGE_INTEGER count;
    QueryPerformanceCounter(&count);
    const uint64_t words[] = {GetCurrentProcessId(), static_cast<uint32_t>(InterlockedIncrement(&files_made)),
                              static_cast<uint64_t>(count.QuadPart)};
    for (const wchar_t* at = L"rattle"; *at; ++at) path[length++] = *at;
    for (uint64_t word : words) {
        path[length++] = L'-';
        for (int shift = 60; shift >= 0; shift -= 4)
            if (word >> shift || !shift) path[length++] = L"0123456789abcdef"[word >> shift & 15];
    }
    for (const wchar_t* at = L".tmp"; *at; ++at) path[length++] = *at;
    path[length] = 0;

    HANDLE file = CreateFileW(path, GENERIC_READ | GENERIC_WRITE | DELETE, 0, nullptr, CREATE_NEW,
                              FILE_ATTRIBUTE_TEMPORARY | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED |
                                  FILE_FLAG_DELETE_ON_CLOSE, nullptr);
    if (file == INVALID_HANDLE_VALUE) return nullptr;
    HANDLE section = nullptr;
    DWORD unused;
    // Without this, the file would take disk space for all of it.
    if (DeviceIoControl(file, FSCTL_SET_SPARSE, nullptr, 0, nullptr, 0, &unused, nullptr))
        section = CreateFileMappingW(file, nullptr, PAGE_READWRITE, static_cast<DWORD>(bytes >> 32),
                                     static_cast<DWORD>(bytes), nullptr);
    CloseHandle(file);
    return section;
}

bool view(HANDLE section, uint64_t base, uint64_t bytes) {
    auto map = optional<MapViewOfFile3Function>("MapViewOfFile3");
    return map && map(section, GetCurrentProcess(), pointer(base), 0, bytes, MEM_REPLACE_PLACEHOLDER,
                      PAGE_READWRITE, nullptr, 0);
}

// A new region of zeros, which is recorded. 0 if it can't be had, or is more than all the memory
// that the machine can give, which Linux refuses too.
uint64_t new_sparse_region(uint64_t size, uint64_t spare) {
    MEMORYSTATUSEX memory = {};
    memory.dwLength = sizeof memory;
    if (!GlobalMemoryStatusEx(&memory) || size > memory.ullTotalPageFile) return 0;
    uint64_t total = round_up(size + spare, HUGE_PAGE);
    HANDLE section = zeros(total);
    if (!section) return 0;
    uint64_t base = reserve_aligned(total, MEM_RESERVE_PLACEHOLDER);
    if (base && !view(section, base, total)) {
        release(base);
        base = 0;
    }
    CloseHandle(section);
    if (!base) return 0;
    Region region = {total, true};
    try {
        region.parts.emplace(base, base + size);
    } catch (const std::bad_alloc&) {
        release(base, true);
        return 0;
    }
    region.used_end = base + size;
    if (!record(base, std::move(region))) {
        release(base, true);
        return 0;
    }
    return base;
}

bool is_zero(uint64_t page) {
    const uint64_t* words = reinterpret_cast<const uint64_t*>(page);
    uint64_t any = 0;
    for (size_t i = 0; i < PAGE / 8; ++i) any |= words[i];
    return !any;
}

// Takes the range out of the region's parts.
void cut(Region& region, uint64_t start, uint64_t end) {
    auto it = region.parts.upper_bound(start);
    if (it != region.parts.begin() && std::prev(it)->second > start) --it;
    while (it != region.parts.end() && it->first < end) {
        uint64_t low = it->first, high = it->second;
        if (high > end) region.parts.emplace(end, high); // first, since it can fail
        if (low < start) (it++)->second = start;
        else it = region.parts.erase(it);
        if (high > end) break;
    }
}

// Makes the range zeros again, and adds to `covered` how much of it is mapped. The caller owns
// those pages, so nobody else unmaps them meanwhile.
bool discard_sparse(uint64_t base, const Region& region, uint64_t start, uint64_t end, uint64_t& covered) {
    if (region.parts.begin()->first >= start && std::prev(region.parts.end())->second <= end) {
        auto unmap = optional<UnmapViewOfFile2Function>("UnmapViewOfFile2");
        HANDLE section = zeros(region.size);
        if (unmap && section) {
            bool done = unmap(GetCurrentProcess(), pointer(base), MEM_PRESERVE_PLACEHOLDER);
            if (done) {
                done = false;
                for (int attempt = 0; attempt < 100 && !done; ++attempt) {
                    if (attempt) Sleep(10);
                    done = view(section, base, region.size);
                }
                CloseHandle(section);
                for (const auto& part : region.parts) covered += part.second - part.first;
                return done;
            }
        }
        if (section) CloseHandle(section);
    }
    for (const auto& part : region.parts) {
        uint64_t low = std::max(start, part.first), high = std::min(end, part.second);
        if (low >= high) continue;
        covered += high - low;
        for (uint64_t at = low; at < high; at += PAGE)
            if (!is_zero(at)) std::memset(pointer(at), 0, PAGE);
    }
    return true;
}

// ---- Mappings

// A new region with `size` bytes mapped, which is recorded. 0 if there is no room. A stack may not grow.
uint64_t new_region(uint64_t size, bool may_grow) {
    uint64_t spare = 0;
    if (may_grow && size >= ROOMY_FROM && size <= (1ull << 40))
        spare = round_up(std::min(size * 3, MOST_SPARE), HUGE_PAGE);
    if (may_grow && size >= SPARSE_FROM) {
        if (uint64_t base = new_sparse_region(size, spare)) return base;
    }
    bool huge_aligned = size >= HUGE_PAGE;
    uint64_t total = size + spare;
    uint64_t base = reserve(total, huge_aligned);
    if (!base && spare) {
        total = size;
        base = reserve(total, huge_aligned);
    }
    if (!base) return 0;
    if (!VirtualAlloc(pointer(base), size, MEM_COMMIT, PAGE_READWRITE)) {
        release(base);
        return 0;
    }
    if (!record(base, {total})) {
        release(base);
        return 0;
    }
    return base;
}

// The first region that ends after `at`. The lock is held and `regions` exists.
Regions::iterator first_after(uint64_t at) {
    auto it = regions->upper_bound(at);
    if (it != regions->begin()) {
        auto before = std::prev(it);
        if (before->first + before->second.size > at) return before;
    }
    return it;
}

int64_t map_memory(uint64_t length, uint32_t protection, uint32_t flags, uint64_t offset) {
    if (!(flags & MAP_ANONYMOUS_) || (flags & MAP_TYPE_) != MAP_PRIVATE_) return E_NOSYS;
    if (flags & ~(MAP_TYPE_ | MAP_ANONYMOUS_ | MAP_NORESERVE_ | MAP_POPULATE_ | MAP_STACK_))
        return E_NOSYS;
    if (protection != PROT_READ_WRITE_) return E_NOSYS;
    if (length == 0 || (offset & (PAGE - 1))) return E_INVAL;
    if (length > ADDRESS_SPACE - PAGE) return E_NOMEM;
    uint64_t base = new_region(round_up(length, PAGE), !(flags & MAP_STACK_));
    return base ? static_cast<int64_t>(base) : E_NOMEM;
}

// Page-rounds a range. False if it isn't one that Linux takes.
bool page_range(uint64_t address, uint64_t length, uint64_t& end) {
    if ((address & (PAGE - 1)) || address >= ADDRESS_SPACE || length > ADDRESS_SPACE - address)
        return false;
    end = address + round_up(length, PAGE);
    return true;
}

int64_t unmap_memory(uint64_t start, uint64_t length) {
    uint64_t end;
    if (length == 0 || !page_range(start, length, end)) return E_INVAL;
    if (holds_this_stack(start, end)) return E_BUSY;

    uint64_t whole = 0;
    bool whole_sparse = false; // released outside the lock, if the call drops just one region
    int64_t result = 0;
    {
        Exclusive guard(regions_lock);
        if (!regions) return 0;
        auto it = first_after(start);
        while (it != regions->end() && it->first < end) {
            uint64_t base = it->first, limit = base + it->second.size;
            uint64_t low = std::max(start, base), high = std::min(end, limit);
            bool sparse = it->second.sparse, drop = false;
            if (sparse) {
                // Windows can't unmap a part of a view, so its pages stay until all of it goes.
                try {
                    cut(it->second, low, high);
                } catch (const std::bad_alloc&) {
                    result = E_NOMEM;
                }
                drop = it->second.parts.empty();
            } else {
                drop = low == base && (high == limit || is_all(high, limit, MEM_RESERVE));
            }
            if (!drop && !sparse) {
                if (!VirtualFree(pointer(low), high - low, MEM_DECOMMIT)) result = E_NOMEM;
                drop = is_all(base, limit, MEM_RESERVE);
            }
            if (!drop) {
                ++it;
                continue;
            }
            it = regions->erase(it);
            if (whole) release(whole, whole_sparse);
            whole = base;
            whole_sparse = sparse;
        }
    }
    if (whole) release(whole, whole_sparse);
    return result;
}

int64_t remap_memory(uint64_t old, uint64_t old_length, uint64_t new_length, uint32_t flags) {
    if (flags & ~MREMAP_MAYMOVE_) return E_NOSYS;
    uint64_t old_end;
    if (old_length == 0 || new_length == 0 || !page_range(old, old_length, old_end)) return E_INVAL;
    if (new_length > ADDRESS_SPACE - PAGE) return E_NOMEM;
    uint64_t old_size = old_end - old, new_size = round_up(new_length, PAGE);
    if (holds_this_stack(old, old_end)) return E_BUSY;

    uint64_t base;
    bool sparse;
    {
        Exclusive guard(regions_lock);
        if (!regions) return E_FAULT;
        auto it = first_after(old);
        if (it == regions->end() || it->first > old || old_end > it->first + it->second.size)
            return E_FAULT;
        base = it->first;
        Region& region = it->second;
        uint64_t limit = base + region.size;
        sparse = region.sparse;
        if (sparse) {
            auto part = region.parts.upper_bound(old);
            if (part == region.parts.begin() || (--part)->second < old_end) return E_FAULT;
            if (new_size < old_size) {
                try {
                    cut(region, old + new_size, old_end);
                } catch (const std::bad_alloc&) {
                    return E_NOMEM;
                }
                return static_cast<int64_t>(old);
            }
            // Only pages that were never used are sure to be zeros.
            if (new_size > old_size && new_size <= limit - old && old_end == region.used_end) {
                part->second = region.used_end = old + new_size;
                return static_cast<int64_t>(old);
            }
        } else if (!is_all(old, old_end, MEM_COMMIT)) {
            return E_FAULT;
        }
        if (new_size == old_size) return static_cast<int64_t>(old);
        if (new_size < old_size) {
            if (!VirtualFree(pointer(old + new_size), old_size - new_size, MEM_DECOMMIT))
                return E_NOMEM;
            return static_cast<int64_t>(old);
        }
        if (!sparse && new_size <= limit - old && is_all(old_end, old + new_size, MEM_RESERVE)) {
            if (!VirtualAlloc(pointer(old_end), new_size - old_size, MEM_COMMIT, PAGE_READWRITE))
                return E_NOMEM;
            return static_cast<int64_t>(old);
        }
        if (!(flags & MREMAP_MAYMOVE_)) return E_NOMEM;
    }

    // The caller owns the old pages, so they are copied without the lock. They are given back as
    // they go, so that both copies never take memory at once.
    uint64_t moved = new_region(new_size, true);
    if (!moved) return E_NOMEM;
    if (sparse) {
        // Zeros are there already, and writing them would take memory.
        for (uint64_t done = 0; done < old_size; done += PAGE)
            if (!is_zero(old + done)) std::memcpy(pointer(moved + done), pointer(old + done), PAGE);
        unmap_memory(old, old_size);
        return static_cast<int64_t>(moved);
    }
    for (uint64_t done = 0; done < old_size; done += MOVE_CHUNK) {
        uint64_t chunk = std::min(MOVE_CHUNK, old_size - done);
        std::memcpy(pointer(moved + done), pointer(old + done), chunk);
        VirtualFree(pointer(old + done), chunk, MEM_DECOMMIT);
    }
    bool drop = false;
    {
        Exclusive guard(regions_lock);
        auto it = regions->find(base);
        if (it != regions->end() && is_all(base, base + it->second.size, MEM_RESERVE)) {
            regions->erase(it);
            drop = true;
        }
    }
    if (drop) release(base);
    return static_cast<int64_t>(moved);
}

// Decommits and commits again, after which the pages read as zeros and take no memory. A thread
// that touches them in between faults, where Linux would let it.
bool discard(uint64_t start, uint64_t length) {
    if (!VirtualFree(pointer(start), length, MEM_DECOMMIT)) return false;
    for (int attempt = 0; attempt < 100; ++attempt) {
        if (VirtualAlloc(pointer(start), length, MEM_COMMIT, PAGE_READWRITE)) return true;
        Sleep(10);
    }
    return false;
}

int64_t advise_memory(uint64_t start, uint64_t length, int32_t advice) {
    uint64_t end;
    if (!page_range(start, length, end)) return E_INVAL;
    switch (advice) {
    case 4: break; // MADV_DONTNEED
    case 0: case 1: case 2: case 3: case 8: case 10: case 11: case 12: case 13: case 14: case 15:
    case 16: case 17: case 20: case 21:
        return 0; // only hints
    default:
        return E_INVAL;
    }
    if (start == end) return 0;
    if (holds_this_stack(start, end)) return E_BUSY;

    Shared guard(regions_lock);
    if (!regions) return E_NOMEM;
    uint64_t covered = 0;
    for (auto it = first_after(start); it != regions->end() && it->first < end; ++it) {
        uint64_t at = std::max(start, it->first);
        uint64_t high = std::min(end, it->first + it->second.size);
        if (it->second.sparse) {
            if (!discard_sparse(it->first, it->second, at, high, covered)) return E_NOMEM;
            continue;
        }
        while (at < high) {
            MEMORY_BASIC_INFORMATION info;
            uint64_t next;
            if (!query(at, high, info, next)) return E_NOMEM;
            if (info.State == MEM_COMMIT) {
                if (!discard(at, next - at)) return E_NOMEM;
                covered += next - at;
            }
            at = next;
        }
    }
    return covered == end - start ? 0 : E_NOMEM;
}

// ---- Time

constexpr int64_t SECOND = 1000000000;
constexpr uint64_t UNIX_EPOCH = 116444736000000000ull; // in FILETIME's 100 ns

struct TimeSpec {
    int64_t seconds, nanoseconds;
};

uint64_t ticks(const FILETIME& time) {
    return (static_cast<uint64_t>(time.dwHighDateTime) << 32) | time.dwLowDateTime;
}

int64_t monotonic_now() {
    LARGE_INTEGER counter, frequency;
    QueryPerformanceCounter(&counter);
    QueryPerformanceFrequency(&frequency);
    return counter.QuadPart / frequency.QuadPart * SECOND +
           counter.QuadPart % frequency.QuadPart * SECOND / frequency.QuadPart;
}

int64_t realtime_now() {
    FILETIME time;
    GetSystemTimePreciseAsFileTime(&time);
    return static_cast<int64_t>(ticks(time) - UNIX_EPOCH) * 100;
}

TimeSpec split(int64_t nanoseconds) {
    TimeSpec result = {nanoseconds / SECOND, nanoseconds % SECOND};
    if (result.nanoseconds < 0) {
        --result.seconds;
        result.nanoseconds += SECOND;
    }
    return result;
}

// In nanoseconds, at most INT64_MAX. False if Linux would refuse it.
bool joined(const TimeSpec& time, int64_t& nanoseconds) {
    if (time.seconds < 0 || time.nanoseconds < 0 || time.nanoseconds >= SECOND) return false;
    if (time.seconds >= INT64_MAX / SECOND - 1) nanoseconds = INT64_MAX;
    else nanoseconds = time.seconds * SECOND + time.nanoseconds;
    return true;
}

int64_t later(int64_t now, int64_t duration) {
    return duration > INT64_MAX - now ? INT64_MAX : now + duration;
}

int64_t clock_now(int32_t clock, int64_t& nanoseconds) {
    switch (clock) {
    case 0: case 8: case 11: // REALTIME, REALTIME_ALARM, TAI
        nanoseconds = realtime_now();
        return 0;
    case 5: { // REALTIME_COARSE
        FILETIME time;
        GetSystemTimeAsFileTime(&time);
        nanoseconds = static_cast<int64_t>(ticks(time) - UNIX_EPOCH) * 100;
        return 0;
    }
    case 1: case 4: case 6: case 7: case 9: // the monotonic kinds
        nanoseconds = monotonic_now();
        return 0;
    case 2: case 3: { // the process's and the thread's processor time
        FILETIME created, exited, kernel, user;
        BOOL known = clock == 2
            ? GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user)
            : GetThreadTimes(GetCurrentThread(), &created, &exited, &kernel, &user);
        if (!known) return E_IO;
        nanoseconds = static_cast<int64_t>(ticks(kernel) + ticks(user)) * 100;
        return 0;
    }
    default:
        return E_INVAL;
    }
}

int64_t clock_resolution(int32_t clock, TimeSpec* result) {
    int64_t unused;
    if (int64_t error = clock_now(clock, unused)) return error;
    int64_t resolution = 100;
    if (clock == 1 || clock == 4 || clock == 7 || clock == 9 || clock == 6) {
        LARGE_INTEGER frequency;
        QueryPerformanceFrequency(&frequency);
        resolution = std::max<int64_t>(1, SECOND / frequency.QuadPart);
    } else if (clock == 2 || clock == 3 || clock == 5) {
        DWORD adjustment, increment;
        BOOL disabled;
        if (!GetSystemTimeAdjustment(&adjustment, &increment, &disabled)) return E_IO;
        resolution = static_cast<int64_t>(increment) * 100;
    }
    if (result) *result = split(resolution);
    return 0;
}

int64_t sleep_until(int32_t clock, int64_t deadline) {
    HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                                          TIMER_ALL_ACCESS);
    int64_t result = 0;
    for (;;) {
        int64_t now;
        result = clock_now(clock, now);
        if (result || now >= deadline) break;
        int64_t left = deadline - now;
        // A clock that can be set is looked at again now and then.
        if (clock == 0) left = std::min(left, SECOND);
        LARGE_INTEGER due;
        due.QuadPart = -(left / 100 + (left % 100 != 0));
        if (!timer || !SetWaitableTimer(timer, &due, 0, nullptr, nullptr, FALSE) ||
            WaitForSingleObject(timer, INFINITE) != WAIT_OBJECT_0)
            Sleep(static_cast<DWORD>(std::min<int64_t>(left / 1000000 + 1, 1000000)));
    }
    if (timer) CloseHandle(timer);
    return result;
}

int64_t sleep_for(const TimeSpec* asked) {
    if (!asked) return E_FAULT;
    int64_t duration;
    if (!joined(*asked, duration)) return E_INVAL;
    if (duration == 0) return 0;
    return sleep_until(1, later(monotonic_now(), duration));
}

int64_t sleep_on_clock(int32_t clock, uint32_t flags, const TimeSpec* asked) {
    if (clock != 0 && clock != 1 && clock != 7) return E_INVAL;
    if (flags & ~1u) return E_INVAL;
    if (!asked) return E_FAULT;
    int64_t time;
    if (!joined(*asked, time)) return E_INVAL;
    if (flags & 1) return sleep_until(clock, time); // TIMER_ABSTIME
    if (time == 0) return 0;
    return sleep_until(1, later(monotonic_now(), time));
}

// ---- Futexes
//
// Each sleeper is a node on its own stack, which waits on its own word. That gives Linux's wake
// counts, which WakeByAddress alone doesn't tell.

struct Waiter {
    const volatile LONG* address;
    Waiter* next;
    uint32_t bits;
    volatile LONG woken;
};

struct Bucket {
    SRWLOCK lock;
    Waiter* first;
};

constexpr size_t BUCKETS = 64;
Bucket buckets[BUCKETS]; // zeros are an unlocked, empty one

Bucket& bucket_of(uint64_t address) {
    return buckets[((address >> 2) ^ (address >> 12)) % BUCKETS];
}

int64_t futex_wait(uint64_t address, uint32_t expected, uint32_t bits, int32_t clock,
                   const int64_t* deadline) {
    Bucket& bucket = bucket_of(address);
    Waiter self = {reinterpret_cast<const volatile LONG*>(address), nullptr, bits, 0};
    {
        Exclusive guard(bucket.lock);
        if (static_cast<uint32_t>(ReadAcquire(self.address)) != expected) return E_AGAIN;
        Waiter** end = &bucket.first;
        while (*end) end = &(*end)->next;
        *end = &self;
    }
    LONG asleep = 0;
    while (!ReadAcquire(&self.woken)) {
        DWORD milliseconds = INFINITE;
        if (deadline) {
            int64_t now;
            if (clock_now(clock, now) || now >= *deadline) break;
            int64_t left = *deadline - now;
            milliseconds = static_cast<DWORD>(
                std::min<int64_t>(left / 1000000 + (left % 1000000 != 0), clock == 0 ? 1000 : 1000000000));
        }
        WaitOnAddress(&self.woken, &asleep, sizeof asleep, milliseconds);
    }
    // A waker holds the lock while it touches the node, so this also waits for it to be done.
    Exclusive guard(bucket.lock);
    if (self.woken) return 0;
    for (Waiter** at = &bucket.first; *at; at = &(*at)->next)
        if (*at == &self) {
            *at = self.next;
            break;
        }
    return E_TIMEDOUT;
}

int64_t futex_wake(uint64_t address, int32_t count, uint32_t bits) {
    Bucket& bucket = bucket_of(address);
    int32_t most = count > 0 ? count : 1; // as Linux
    int32_t done = 0;
    Exclusive guard(bucket.lock);
    Waiter** at = &bucket.first;
    while (*at && done < most) {
        Waiter* waiter = *at;
        if (reinterpret_cast<uint64_t>(waiter->address) != address || !(waiter->bits & bits)) {
            at = &waiter->next;
            continue;
        }
        *at = waiter->next;
        void* word = const_cast<LONG*>(&waiter->woken);
        WriteRelease(&waiter->woken, 1);
        WakeByAddressSingle(word);
        ++done;
    }
    return done;
}

int64_t futex(uint64_t address, uint32_t operation, uint32_t value, const TimeSpec* timeout,
              uint32_t bits) {
    uint32_t command = operation & ~(128u | 256u); // PRIVATE_FLAG, CLOCK_REALTIME
    bool realtime = (operation & 256u) != 0;
    if (command != 0 && command != 1 && command != 9 && command != 10) return E_NOSYS;
    if (realtime && command != 9) return E_NOSYS;
    if (!address) return E_FAULT;
    if (address & 3) return E_INVAL;
    bool has_bits = command == 9 || command == 10;
    if (has_bits && !bits) return E_INVAL;
    if (!has_bits) bits = ~0u;
    if (command == 1 || command == 10) return futex_wake(address, static_cast<int32_t>(value), bits);

    int32_t clock = realtime ? 0 : 1;
    int64_t deadline = 0;
    if (timeout) {
        int64_t time;
        if (!joined(*timeout, time)) return E_INVAL;
        deadline = command == 9 ? time : later(monotonic_now(), time); // WAIT_BITSET's is absolute
    }
    return futex_wait(address, value, bits, clock, timeout ? &deadline : nullptr);
}

// ---- Randomness and processors

int64_t random_bytes(uint8_t* buffer, uint64_t length, uint32_t flags) {
    if (flags & ~7u || (flags & 6u) == 6u) return E_INVAL;
    length = std::min<uint64_t>(length, 0x1ffffff); // as Linux
    if (length && !buffer) return E_FAULT;
    if (length && !BCRYPT_SUCCESS(BCryptGenRandom(nullptr, buffer, static_cast<ULONG>(length),
                                                  BCRYPT_USE_SYSTEM_PREFERRED_RNG)))
        return E_IO;
    return static_cast<int64_t>(length);
}

// Processors are numbered through the groups in order.
int64_t affinity(uint64_t pid, uint64_t size, uint8_t* mask) {
    if (static_cast<uint32_t>(pid) != 0) return E_NOSYS;
    size = static_cast<uint32_t>(size);
    DWORD count = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
    if (!count) return E_IO;
    uint64_t bytes = (count + 63ull) / 64 * 8;
    if (size % 8 || size < bytes) return E_INVAL;
    if (!mask) return E_FAULT;
    std::memset(mask, 0, bytes);
    DWORD_PTR process = 0, system = 0;
    if (GetActiveProcessorGroupCount() == 1 &&
        GetProcessAffinityMask(GetCurrentProcess(), &process, &system) && process) {
        uint64_t word = process;
        std::memcpy(mask, &word, sizeof word);
    } else {
        for (DWORD at = 0; at < count; ++at) mask[at / 8] |= static_cast<uint8_t>(1u << (at % 8));
    }
    return static_cast<int64_t>(bytes);
}

int64_t current_processor(uint32_t* processor, uint32_t* node) {
    PROCESSOR_NUMBER current;
    GetCurrentProcessorNumberEx(&current);
    if (processor) {
        uint32_t index = current.Number;
        for (WORD group = 0; group < current.Group; ++group) index += GetActiveProcessorCount(group);
        *processor = index;
    }
    if (node) {
        USHORT found = 0;
        *node = GetNumaProcessorNodeEx(&current, &found) && found != 0xffff ? found : 0;
    }
    return 0;
}

} // namespace

extern "C" int64_t win_memory(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d,
                              uint64_t e, uint64_t f) noexcept {
    static_cast<void>(e);
    uint32_t a32 = static_cast<uint32_t>(a), b32 = static_cast<uint32_t>(b),
             c32 = static_cast<uint32_t>(c), d32 = static_cast<uint32_t>(d);
    switch (number) {
    case 9: return map_memory(b, c32, d32, f);
    case 11: return unmap_memory(a, b);
    case 24:
        SwitchToThread();
        return 0;
    case 25: return remap_memory(a, b, c, d32);
    case 28: return advise_memory(a, b, static_cast<int32_t>(c32));
    case 35: return sleep_for(reinterpret_cast<const TimeSpec*>(a));
    case 96: { // gettimeofday: a timeval and a timezone, either of which may be null
        if (a) {
            TimeSpec now = split(realtime_now());
            now.nanoseconds /= 1000;
            *reinterpret_cast<TimeSpec*>(a) = now;
        }
        if (b) std::memset(pointer(b), 0, 8);
        return 0;
    }
    case 201: { // time
        int64_t seconds = split(realtime_now()).seconds;
        if (a) *reinterpret_cast<int64_t*>(a) = seconds;
        return seconds;
    }
    case 202:
        return futex(a, b32, c32, reinterpret_cast<const TimeSpec*>(d), static_cast<uint32_t>(f));
    case 204: return affinity(a, b, reinterpret_cast<uint8_t*>(c));
    case 228: {
        int64_t now;
        if (int64_t error = clock_now(static_cast<int32_t>(a32), now)) return error;
        if (!b) return E_FAULT;
        *reinterpret_cast<TimeSpec*>(b) = split(now);
        return 0;
    }
    case 229: return clock_resolution(static_cast<int32_t>(a32), reinterpret_cast<TimeSpec*>(b));
    case 230:
        return sleep_on_clock(static_cast<int32_t>(a32), b32, reinterpret_cast<const TimeSpec*>(c));
    case 309: return current_processor(reinterpret_cast<uint32_t*>(a), reinterpret_cast<uint32_t*>(b));
    case 318: return random_bytes(reinterpret_cast<uint8_t*>(a), b, c32);
    default: return E_NOSYS;
    }
}
