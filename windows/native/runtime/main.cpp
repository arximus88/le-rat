// Native Windows x64 entry and thread runtime for the Rattle bootstrap.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <intrin.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>
#include <stdexcept>
#include <string>
#include <vector>

using u64 = uint64_t;
using i64 = int64_t;

extern "C" {
    extern uintptr_t rattle_bounds[6];
    extern unsigned char rattle_base[];
    extern const uint64_t win_local_layout[2];
    extern const uint64_t win_stack_size; // the linked one, as from --stack-size
    [[noreturn]] void win_enter(uintptr_t low, size_t child_stack);
    void win_run_child(u64 entry, u64 arg, u64 floor, u64 locals);
    i64 win_io(u64, u64, u64, u64, u64, u64, u64) noexcept;
#ifndef WIN_TINY
    i64 win_memory(u64, u64, u64, u64, u64, u64, u64) noexcept;
#endif
}

namespace {
constexpr size_t HostReserve = 512 * 1024;
// Child threads receive stack_floor() directly in r15. Keep at least
// DEFAULT_FOREIGN_STACK_BYTES plus space for the dispatch frame and Win32
// calls below that floor. The main thread adds its own Rattle reserve.
static_assert(HostReserve >= (100 + 32) * 1024);
// Linux gives the main thread at least this by its usual limit. Windows has no such limit.
constexpr size_t LeastMainStack = 8 * 1024 * 1024;
// What the frames between a thread's start and its Rattle code take at most.
constexpr size_t EntryFrames = 1024;
constexpr size_t AboveEntry = 64 * 1024;
constexpr size_t MostStack = size_t(1) << 40;
size_t main_stack = 0;
bool trace = false;

// Rattle checks r15 before making a frame. It can skip over the NT guard
// page, so the whole permitted range must already be committed and writable.
// CreateThread's size is a commit request, independent of the PE default.
// Rattle gets what was asked for and no more, so that it overflows where it
// does on Linux.
size_t stack_bytes(size_t requested) { return requested + HostReserve + AboveEntry; }

__declspec(noinline) uintptr_t stack_floor(size_t requested) {
    ULONG_PTR low = 0, high = 0;
    GetCurrentThreadStackLimits(&low, &high);
    const uintptr_t here = reinterpret_cast<uintptr_t>(_AddressOfReturnAddress());
    const uintptr_t floor = (here - EntryFrames - requested) & ~uintptr_t(15);
    const uintptr_t bottom = floor - HostReserve;
    MEMORY_BASIC_INFORMATION region{};
    if (high <= low || requested > high - low || bottom < low ||
        !VirtualQuery(reinterpret_cast<void*>(bottom), &region, sizeof(region)) ||
        region.State != MEM_COMMIT || region.Protect != PAGE_READWRITE ||
        reinterpret_cast<uintptr_t>(region.BaseAddress) + region.RegionSize < high) {
        std::fputs("Rattle could not obtain a fully committed Windows stack\n", stderr);
        ExitProcess(124);
    }
    return floor;
}

// Each of the two string lists has a corresponding NULL-terminated pointer
// list. The six bounds are the fields read by library/std/src/env.rt.
struct Inputs {
    std::vector<char> bytes;
    std::vector<uintptr_t> addresses;

    void add(const wchar_t* text) {
        const int count = WideCharToMultiByte(CP_UTF8, 0, text, -1, nullptr, 0, nullptr, nullptr);
        if (!count) throw std::runtime_error("invalid UTF-16 input");
        const auto start = bytes.size();
        bytes.resize(start + count);
        if (!WideCharToMultiByte(CP_UTF8, 0, text, -1, bytes.data() + start, count, nullptr, nullptr))
            throw std::runtime_error("cannot convert input to UTF-8");
        addresses.push_back(start);
    }

    void add_folder(const wchar_t* name, const wchar_t* source) {
        wchar_t folder[1024];
        if (GetEnvironmentVariableW(name, nullptr, 0) || GetLastError() != ERROR_ENVVAR_NOT_FOUND) return;
        const DWORD length = GetEnvironmentVariableW(source, folder, 1024);
        if (!length || length >= 1024) return;
        std::replace(folder, folder + length, L'\\', L'/');
        // An absolute path begins with a slash, as in the current directory's.
        const bool has_drive = length > 1 && folder[1] == L':';
        add((std::wstring(name) + (has_drive ? L"=/" : L"=") + folder).c_str());
    }

    Inputs(int argc, wchar_t** argv) {
        for (int i = 0; i < argc; ++i) add(argv[i]);
        const auto variables = bytes.size();
        addresses.push_back(UINTPTR_MAX);
        const auto envp = addresses.size();
        std::unique_ptr<wchar_t, decltype(&FreeEnvironmentStringsW)> env(
            GetEnvironmentStringsW(), FreeEnvironmentStringsW);
        if (!env) throw std::runtime_error("GetEnvironmentStringsW failed");
        for (auto p = env.get(); *p; p += std::wcslen(p) + 1)
            if (*p != L'=') add(p);
        // std looks here for the folders that Windows names otherwise.
        add_folder(L"TMPDIR", L"TEMP");
        add_folder(L"HOME", L"USERPROFILE");
        addresses.push_back(UINTPTR_MAX);
        auto strings = reinterpret_cast<uintptr_t>(bytes.data());
        for (auto& ptr : addresses) ptr = (ptr == UINTPTR_MAX) ? 0 : strings + ptr;
        rattle_bounds[0] = strings;
        rattle_bounds[1] = strings + variables;
        rattle_bounds[2] = strings + bytes.size();
        rattle_bounds[3] = reinterpret_cast<uintptr_t>(addresses.data());
        rattle_bounds[4] = reinterpret_cast<uintptr_t>(addresses.data() + envp);
        rattle_bounds[5] = reinterpret_cast<uintptr_t>(addresses.data() + addresses.size());
    }
};

struct Worker {
    u64 entry, argument, size;
    void* locals = nullptr;
    ~Worker() {
        if (locals) VirtualFree(locals, 0, MEM_RELEASE);
    }
};

DWORD WINAPI run_worker(void* opaque) {
    std::unique_ptr<Worker> task(static_cast<Worker*>(opaque));
    uintptr_t delta = 0;
    if (task->locals) {
        const auto base = reinterpret_cast<uintptr_t>(rattle_base) + win_local_layout[0];
        delta = reinterpret_cast<uintptr_t>(task->locals) - base;
    }
    win_run_child(task->entry, task->argument, stack_floor(task->size), delta);
    return 0;
}

i64 spawn(u64 entry, u64 arg, u64 size) noexcept {
    if (!size) size = win_stack_size;
    if (size > MostStack) return 0;
    auto* task = new (std::nothrow) Worker{entry, arg, size};
    if (!task) return 0;
    if (win_local_layout[1]) {
        task->locals = VirtualAlloc(nullptr, win_local_layout[1], MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if (!task->locals) {
            delete task;
            return 0;
        }
    }
    auto handle = CreateThread(nullptr, stack_bytes(size),
                               run_worker, task, 0, nullptr);
    if (!handle) {
        delete task;
        return 0;
    }
    CloseHandle(handle);
    return 1;
}

// A panic or an overflow ends in a trap. Windows would look for handlers by unwinding the stack, but
// Rattle's frames have no unwind records, so it can take other words for return addresses and end
// with another status. Nothing handles a fault in Rattle's code, so this ends the process at once.
LONG CALLBACK end_at_fault(EXCEPTION_POINTERS* fault) {
    DWORD64 image = 0;
    const DWORD64 at = fault->ContextRecord->Rip;
    const DWORD code = fault->ExceptionRecord->ExceptionCode;
    if (code >> 30 == 3 || code == EXCEPTION_BREAKPOINT) {
        HMODULE module = nullptr;
        if (GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                               reinterpret_cast<LPCWSTR>(at), &module) &&
            module == reinterpret_cast<HMODULE>(rattle_base) && !RtlLookupFunctionEntry(at, &image, nullptr))
            TerminateProcess(GetCurrentProcess(), code);
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

DWORD WINAPI run_main(void*) {
    win_enter(stack_floor(main_stack), win_stack_size);
}
} // namespace

extern "C" i64 win_service(u64 op, u64 a, u64 b, u64 c, u64 d, u64 e, u64 f) noexcept {
    // Keep these cases in sync with compiler/backend/runtime/src/linux.rt.
    switch (op) {
        case 65536: return spawn(a, b, c);
        // symbols.py LIBC order. Only native Rattle workers can enter the
        // compiled image. Hosted C callbacks are excluded at link time.
        case 65537: ExitProcess(static_cast<UINT>(a & 0xff)); // exit
        case 65538: // mprotect
        case 65539: // pthread_create
        case 65540: // pthread_detach
            std::fputs("Rattle reached an unsupported hosted thread operation\n", stderr);
            ExitProcess(123);
        case 65541: return reinterpret_cast<intptr_t>(TlsGetValue(static_cast<DWORD>(a)));
        case 65542: {
            const auto slot = TlsAlloc();
            if (slot == TLS_OUT_OF_INDEXES) return 11;
            *reinterpret_cast<uint32_t*>(a) = slot;
            return 0;
        }
        case 65543: return GetCurrentThreadId();
        case 65544: return TlsSetValue(static_cast<DWORD>(a), reinterpret_cast<void*>(b)) ? 0 : 22;
        // A Rattle main returns u8. Its caller intentionally leaves the
        // unrelated upper bytes of rax unspecified, just as exit_group does.
        case 231: ExitProcess(static_cast<UINT>(a & 0xff));
        case 60: ExitThread(static_cast<DWORD>(a & 0xff));
        case 13: return a == 13 ? 0 : -38; // Win32 already reports closed pipes to WriteFile.
        case 39: return GetCurrentProcessId();
        case 186: return GetCurrentThreadId();
        default: break;
    }
    i64 result = -38;
#ifndef WIN_TINY
    result = win_memory(op, a, b, c, d, e, f);
#endif
    if (result == -38) result = win_io(op, a, b, c, d, e, f);
    if (trace && result < 0) {
        std::fprintf(stderr, "Rattle/Win32 operation %llu returned %lld\n",
                     static_cast<unsigned long long>(op), static_cast<long long>(result));
    }
    return result;
}

int wmain(int argc, wchar_t** argv) {
    trace = GetEnvironmentVariableW(L"RATTLE_WINDOWS_TRACE", nullptr, 0) > 0;
    try {
        Inputs inputs(argc, argv);
        AddVectoredExceptionHandler(1, end_at_fault);
        // If there's no room, half of it may do, as on Linux.
        HANDLE primary = nullptr;
        for (main_stack = std::min<size_t>(std::max<size_t>(win_stack_size, LeastMainStack), MostStack);
             !primary && main_stack >= 64 * 1024; main_stack /= 2) {
            primary = CreateThread(nullptr, stack_bytes(main_stack), run_main, nullptr, CREATE_SUSPENDED, nullptr);
            if (primary) break;
        }
        if (!primary) throw std::runtime_error("failed to create the main Rattle thread");
        ResumeThread(primary);
        DWORD status = 125;
        if (WaitForSingleObject(primary, INFINITE) != WAIT_OBJECT_0 ||
            !GetExitCodeThread(primary, &status)) ExitProcess(125);
        CloseHandle(primary);
        return static_cast<int>(status);
    } catch (const std::exception& e) {
        std::fprintf(stderr, "Rattle startup failed: %s\n", e.what());
        return 125;
    }
}

