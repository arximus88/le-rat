// Native tests of win_memory. Peak memory stays under about 100 MiB.
//
// Build: cl /std:c++17 /EHsc /MT /O2 /W4 win_memory.cpp test_memory.cpp

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <psapi.h>

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <random>
#include <thread>
#include <vector>

extern "C" int64_t win_memory(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d,
                              uint64_t e, uint64_t f) noexcept;

namespace {

std::atomic<int> failures{0};
std::atomic<int> checks{0};

#define CHECK(condition)                                                        \
    do {                                                                        \
        ++checks;                                                               \
        if (!(condition)) {                                                     \
            ++failures;                                                         \
            std::printf("FAIL line %d: %s\n", __LINE__, #condition);            \
        }                                                                       \
    } while (0)

constexpr uint64_t KIB = 1024, MIB = 1024 * KIB, GIB = 1024 * MIB;

template <class T> uint64_t arg(T* pointer) { return reinterpret_cast<uint64_t>(pointer); }

int64_t call(uint64_t number, uint64_t a = 0, uint64_t b = 0, uint64_t c = 0, uint64_t d = 0,
             uint64_t e = 0, uint64_t f = 0) {
    return win_memory(number, a, b, c, d, e, f);
}

int64_t map(uint64_t length, uint64_t flags = 0x22, uint64_t protection = 3) {
    return call(9, 0, length, protection, flags, static_cast<uint64_t>(-1), 0);
}
int64_t unmap(int64_t at, uint64_t length) { return call(11, at, length); }
int64_t remap(int64_t at, uint64_t old_length, uint64_t new_length, uint64_t flags = 1) {
    return call(25, at, old_length, new_length, flags);
}
int64_t advise(int64_t at, uint64_t length, uint64_t advice) { return call(28, at, length, advice); }

uint8_t* bytes(int64_t at) { return reinterpret_cast<uint8_t*>(at); }

DWORD state(int64_t at) {
    MEMORY_BASIC_INFORMATION info = {};
    VirtualQuery(bytes(at), &info, sizeof info);
    return info.State;
}

bool all(int64_t at, uint64_t length, uint8_t value) {
    for (uint64_t i = 0; i < length; ++i)
        if (bytes(at)[i] != value) return false;
    return true;
}

void test_unhandled() {
    CHECK(call(0) == -38);
    CHECK(call(1) == -38);
    CHECK(call(56) == -38);
    CHECK(call(60) == -38);
    CHECK(call(99) == -38);
    CHECK(call(~0ull) == -38);
}

void test_mapping() {
    CHECK(map(0) == -22);
    CHECK(map(4096, 0x22, 7) == -38);  // never executable
    CHECK(map(4096, 0x22, 5) == -38);
    CHECK(map(4096, 0x32) == -38);     // MAP_FIXED
    CHECK(map(4096, 0x02) == -38);     // of a file
    CHECK(map(4096, 0x21) == -38);     // shared
    CHECK(map(1ull << 47) == -12);
    CHECK(map(1ull << 45) == -12);     // more than can be committed

    int64_t one = map(1);
    CHECK(one > 0 && (one & 4095) == 0);
    CHECK(all(one, 4096, 0));
    CHECK(unmap(one, 1) == 0);
    CHECK(state(one) == MEM_FREE);

    int64_t stack = map(64 * KIB, 0x20022);
    CHECK(stack > 0);
    CHECK(unmap(stack, 64 * KIB) == 0);
    CHECK(state(stack) == MEM_FREE);

    for (uint64_t length : {2 * MIB - 16, 2 * MIB, 3 * MIB}) {
        int64_t segment = map(length);
        CHECK(segment > 0 && (segment % static_cast<int64_t>(2 * MIB)) == 0);
        CHECK(all(segment, length, 0));
        CHECK(unmap(segment, length) == 0);
        CHECK(state(segment) == MEM_FREE);
    }
    CHECK(unmap(0x10000, 0) == -22);
    CHECK(unmap(0x10001, 4096) == -22);
    CHECK(unmap(0x10000, ~0ull) == -22);
}

void test_partial_unmap() {
    int64_t at = map(64 * KIB);
    CHECK(at > 0);
    std::memset(bytes(at), 7, 64 * KIB);
    CHECK(unmap(at + 16 * KIB, 8 * KIB) == 0);
    CHECK(state(at + 16 * KIB) == MEM_RESERVE);
    CHECK(all(at, 16 * KIB, 7));
    CHECK(all(at + 24 * KIB, 40 * KIB, 7));
    CHECK(unmap(at + 16 * KIB, 8 * KIB) == 0); // again, which Linux allows
    CHECK(unmap(at, 16 * KIB) == 0);
    CHECK(all(at + 24 * KIB, 40 * KIB, 7));
    CHECK(unmap(at + 24 * KIB, 40 * KIB) == 0);
    CHECK(state(at) == MEM_FREE);

    // A large one, which reserves more than it commits, from the back.
    int64_t large = map(4 * MIB);
    CHECK(large > 0);
    CHECK(unmap(large + 2 * MIB, 2 * MIB) == 0);
    CHECK(state(large) == MEM_COMMIT);
    CHECK(unmap(large, 2 * MIB) == 0);
    CHECK(state(large) == MEM_FREE);

    // Memory that isn't ours stays.
    void* foreign = VirtualAlloc(nullptr, 8192, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    CHECK(foreign != nullptr);
    int64_t address = reinterpret_cast<int64_t>(foreign);
    CHECK(unmap(address, 8192) == 0);
    CHECK(state(address) == MEM_COMMIT);
    CHECK(advise(address, 8192, 4) == -12);
    CHECK(remap(address, 8192, 16384) == -14);
    VirtualFree(foreign, 0, MEM_RELEASE);

    // Nor does the stack that the caller runs on go.
    char local = 0;
    int64_t page = static_cast<int64_t>(arg(&local) & ~4095ull);
    CHECK(unmap(page, 4096) == -16);
    CHECK(advise(page, 4096, 4) == -16);
}

void test_remap() {
    CHECK(remap(0x10001, 4096, 8192) == -22);
    CHECK(remap(0x10000, 4096, 0) == -22);
    CHECK(remap(0x10000, 4096, 8192, 3) == -38);

    // Small: it has no spare room, so it has to move.
    int64_t small = map(64 * KIB);
    std::memset(bytes(small), 3, 64 * KIB);
    CHECK(remap(small, 64 * KIB, 128 * KIB, 0) == -12);
    CHECK(all(small, 64 * KIB, 3));
    int64_t moved = remap(small, 64 * KIB, 128 * KIB);
    CHECK(moved > 0 && moved != small);
    CHECK(state(small) == MEM_FREE);
    CHECK(all(moved, 64 * KIB, 3));
    CHECK(all(moved + 64 * KIB, 64 * KIB, 0));
    CHECK(unmap(moved, 128 * KIB) == 0);

    // Large: grows in place, shrinks, grows again with zeros, then outgrows its room and moves.
    int64_t at = map(MIB);
    std::memset(bytes(at), 5, MIB);
    CHECK(remap(at, MIB, 2 * MIB, 0) == at);
    CHECK(all(at, MIB, 5));
    CHECK(all(at + MIB, MIB, 0));
    std::memset(bytes(at), 6, 2 * MIB);
    CHECK(remap(at, 2 * MIB, MIB) == at);
    CHECK(state(at + MIB) == MEM_RESERVE);
    CHECK(remap(at, 2 * MIB, 3 * MIB) == -14); // the old range isn't all mapped
    CHECK(remap(at, MIB, 2 * MIB) == at);
    CHECK(all(at + MIB, MIB, 0));
    int64_t distant = remap(at, 2 * MIB, 24 * MIB);
    CHECK(distant > 0 && distant != at);
    CHECK(state(at) == MEM_FREE);
    CHECK(all(distant, MIB, 6));
    CHECK(all(distant + MIB, 23 * MIB, 0));
    CHECK(unmap(distant, 24 * MIB) == 0);
    CHECK(state(distant) == MEM_FREE);
}

void test_advise() {
    int64_t at = map(MIB);
    std::memset(bytes(at), 9, MIB);
    CHECK(advise(at, MIB, 14) == 0);
    CHECK(advise(at, MIB, 15) == 0);
    CHECK(advise(at, MIB, 8) == 0);
    CHECK(advise(at, MIB, 999) == -22);
    CHECK(advise(at + 1, 4096, 4) == -22);
    CHECK(advise(at, 0, 4) == 0);
    CHECK(advise(at + 8 * KIB, 16 * KIB - 5, 4) == 0);
    CHECK(all(at, 8 * KIB, 9));
    CHECK(all(at + 8 * KIB, 16 * KIB, 0));
    CHECK(all(at + 24 * KIB, MIB - 24 * KIB, 9));
    std::memset(bytes(at), 1, MIB); // still writable
    CHECK(unmap(at + 64 * KIB, 4096) == 0);
    CHECK(advise(at, 128 * KIB, 4) == -12); // a hole, but the rest is discarded
    CHECK(all(at, 64 * KIB, 0));
    CHECK(all(at + 68 * KIB, 60 * KIB, 0));
    CHECK(unmap(at, MIB) == 0);
}

uint64_t committed() {
    PROCESS_MEMORY_COUNTERS_EX counters = {};
    K32GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                            sizeof counters);
    return counters.PrivateUsage;
}

int files_left() {
    wchar_t path[MAX_PATH + 64];
    DWORD length = GetTempPathW(MAX_PATH, path);
    swprintf_s(path + length, 64, L"rattle-%lx-*.tmp", GetCurrentProcessId());
    WIN32_FIND_DATAW found;
    HANDLE search = FindFirstFileW(path, &found);
    if (search == INVALID_HANDLE_VALUE) return 0;
    int count = 1;
    while (FindNextFileW(search, &found)) ++count;
    FindClose(search);
    return count;
}

// Mappings that take memory only where they are touched.
void test_sparse() {
    constexpr uint64_t SIZE = 6 * GIB;
    uint64_t before = committed();
    int64_t at = map(SIZE);
    CHECK(at > 0 && at % static_cast<int64_t>(2 * MIB) == 0);
    if (at <= 0) return;
    for (uint64_t offset = 0; offset < SIZE; offset += 64 * MIB) {
        CHECK(all(at + offset, 4096, 0));
        bytes(at)[offset] = static_cast<uint8_t>(1 + offset / (64 * MIB));
    }
    CHECK(committed() - before < 100 * MIB);
    CHECK(bytes(at)[64 * MIB] == 2 && bytes(at)[SIZE - 64 * MIB] == 96);

    // Windows itself can fill pages that nothing touched.
    HANDLE from, to;
    DWORD count = 0;
    CHECK(CreatePipe(&from, &to, nullptr, 0));
    CHECK(WriteFile(to, "read", 4, &count, nullptr));
    CHECK(ReadFile(from, bytes(at) + 5 * MIB, 4, &count, nullptr) && count == 4);
    CHECK(std::memcmp(bytes(at) + 5 * MIB, "read", 5) == 0);
    CloseHandle(from);
    CloseHandle(to);

    // A part, and then everything, becomes zeros again.
    CHECK(advise(at + 64 * MIB, 4096, 4) == 0);
    CHECK(bytes(at)[64 * MIB] == 0 && bytes(at)[0] == 1 && bytes(at)[128 * MIB] == 3);
    CHECK(advise(at, SIZE, 4) == 0);
    for (uint64_t offset = 0; offset < SIZE; offset += 64 * MIB) CHECK(bytes(at)[offset] == 0);
    bytes(at)[7] = 7; // still writable

    // It grows in place with zeros. What it gave up is never shown again.
    CHECK(remap(at, SIZE, SIZE + 64 * MIB, 0) == at);
    CHECK(all(at + SIZE, MIB, 0));
    bytes(at)[SIZE] = 9;
    CHECK(remap(at, SIZE + 64 * MIB, SIZE) == at);
    CHECK(remap(at, SIZE + 4096, SIZE + 8192) == -14);
    CHECK(remap(at, SIZE, SIZE + 64 * MIB, 0) == -12);

    // Holes, until nothing is left.
    CHECK(unmap(at + 128 * MIB, SIZE - 192 * MIB) == 0);
    CHECK(advise(at, SIZE, 4) == -12);
    CHECK(remap(at, 192 * MIB, 256 * MIB) == -14);
    bytes(at)[7] = 7;
    bytes(at)[SIZE - 1] = 8;
    CHECK(unmap(at, 64 * MIB) == 0);
    CHECK(unmap(at + 64 * MIB, 64 * MIB) == 0);
    CHECK(bytes(at)[SIZE - 1] == 8);
    CHECK(unmap(at, SIZE) == 0);
    CHECK(state(at) == MEM_FREE);

    // From committed memory to a file and to another one.
    int64_t small = map(16 * MIB);
    std::memset(bytes(small), 3, 16 * MIB);
    int64_t large = remap(small, 16 * MIB, 80 * MIB);
    CHECK(large > 0 && large != small && state(small) == MEM_FREE);
    CHECK(all(large, 16 * MIB, 3) && all(large + 16 * MIB, 64 * MIB, 0));
    int64_t larger = remap(large, 80 * MIB, 2 * GIB);
    CHECK(larger > 0 && larger != large && state(large) == MEM_FREE);
    CHECK(all(larger, 16 * MIB, 3) && all(larger + 16 * MIB, 80 * MIB, 0));
    CHECK(files_left() <= 1);
    CHECK(unmap(larger, 2 * GIB) == 0);
    CHECK(files_left() == 0);
    CHECK(committed() - before < 100 * MIB);

    std::vector<std::thread> threads;
    for (unsigned id = 0; id < 8; ++id)
        threads.emplace_back([id] {
            for (int round = 0; round < 20; ++round) {
                int64_t mine = map(GIB);
                CHECK(mine > 0);
                for (uint64_t offset = 0; offset < GIB; offset += 32 * MIB) {
                    CHECK(bytes(mine)[offset] == 0);
                    bytes(mine)[offset] = static_cast<uint8_t>(id + 1);
                }
                CHECK(advise(mine, GIB, 4) == 0);
                for (uint64_t offset = 0; offset < GIB; offset += 32 * MIB) CHECK(bytes(mine)[offset] == 0);
                CHECK(unmap(mine, GIB) == 0);
            }
        });
    for (auto& thread : threads) thread.join();
    CHECK(files_left() == 0);
}

void test_concurrent_memory() {
    std::vector<std::thread> threads;
    for (unsigned id = 0; id < 8; ++id)
        threads.emplace_back([id] {
            std::mt19937 random(id);
            struct Block { int64_t at; uint64_t length; uint8_t value; };
            std::vector<Block> held;
            for (int step = 0; step < 600; ++step) {
                unsigned choice = random() % 5;
                if (held.size() < 4 || (choice == 0 && held.size() < 8)) {
                    uint64_t length = (1 + random() % 160) * 4096;
                    int64_t at = map(length);
                    CHECK(at > 0);
                    CHECK(all(at, length, 0));
                    uint8_t value = static_cast<uint8_t>(1 + random() % 250);
                    std::memset(bytes(at), value, length);
                    held.push_back({at, length, value});
                    continue;
                }
                size_t index = random() % held.size();
                Block& block = held[index];
                CHECK(all(block.at, block.length, block.value));
                if (choice == 1) {
                    uint64_t length = block.length + (1 + random() % 64) * 4096;
                    int64_t at = remap(block.at, block.length, length);
                    CHECK(at > 0);
                    CHECK(all(at, block.length, block.value));
                    std::memset(bytes(at), block.value, length);
                    block.at = at;
                    block.length = length;
                } else if (choice == 2) {
                    CHECK(advise(block.at, block.length, 4) == 0);
                    CHECK(all(block.at, block.length, 0));
                    std::memset(bytes(block.at), block.value, block.length);
                } else {
                    CHECK(unmap(block.at, block.length) == 0);
                    held.erase(held.begin() + index);
                }
            }
            for (const Block& block : held) CHECK(unmap(block.at, block.length) == 0);
        });
    for (auto& thread : threads) thread.join();
}

struct Spec {
    int64_t seconds, nanoseconds;
};

int64_t now(uint64_t clock) {
    Spec time = {};
    CHECK(call(228, clock, arg(&time)) == 0);
    return time.seconds * 1000000000 + time.nanoseconds;
}

void test_futex() {
    alignas(4) static std::atomic<uint32_t> word{0};
    uint64_t address = arg(&word);
    Spec short_time = {0, 30000000};
    CHECK(call(202, 0, 129, 1) == -14);
    CHECK(call(202, address + 1, 129, 1) == -22);
    CHECK(call(202, address, 131, 1) == -38); // requeue
    CHECK(call(202, address, 128, 1) == -11);
    CHECK(call(202, address, 129, 1) == 0);

    int64_t start = now(1);
    CHECK(call(202, address, 128, 0, arg(&short_time)) == -110);
    CHECK(now(1) - start >= 30000000);
    Spec bad = {0, 1000000000};
    CHECK(call(202, address, 128, 0, arg(&bad)) == -22);

    for (uint64_t clock : {1ull, 0ull}) {
        start = now(clock);
        int64_t deadline = start + 30000000;
        Spec absolute = {deadline / 1000000000, deadline % 1000000000};
        uint64_t operation = 9 | 128 | (clock == 0 ? 256 : 0);
        CHECK(call(202, address, operation, 0, arg(&absolute), 0, 0xffffffff) == -110);
        CHECK(now(clock) >= deadline);
    }

    // Exact counts, and a bit set that doesn't match stays asleep.
    std::atomic<int> returned{0};
    std::vector<std::thread> sleepers;
    for (unsigned i = 0; i < 6; ++i)
        sleepers.emplace_back([&, i] {
            CHECK(call(202, address, 9 | 128, 0, 0, 0, i == 0 ? 2 : 1) == 0);
            ++returned;
        });
    Sleep(100);
    CHECK(returned == 0);
    CHECK(call(202, address, 129, 1) == 1);
    CHECK(call(202, address, 129, 2) == 2);
    CHECK(call(202, address, 10 | 128, 100, 0, 0, 4) == 0);
    CHECK(call(202, address, 129, 0x7fffffff) == 3);
    for (auto& thread : sleepers) thread.join();
    CHECK(returned == 6);

    // A lock of three states over the futex; a lost wake would hang.
    static std::atomic<uint32_t> lock{0};
    static uint64_t counter = 0;
    std::vector<std::thread> threads;
    for (int i = 0; i < 8; ++i)
        threads.emplace_back([] {
            for (int round = 0; round < 5000; ++round) {
                uint32_t seen = 0;
                if (!lock.compare_exchange_strong(seen, 1)) {
                    if (seen != 2) seen = lock.exchange(2);
                    while (seen != 0) {
                        call(202, arg(&lock), 128, 2);
                        seen = lock.exchange(2);
                    }
                }
                ++counter;
                if (lock.exchange(0) == 2) call(202, arg(&lock), 129, 1);
            }
        });
    for (auto& thread : threads) thread.join();
    CHECK(counter == 40000);

    // Timeouts racing wakes leave no node behind.
    Spec tiny = {0, 1000000};
    std::atomic<bool> done{false};
    std::thread waker([&] {
        while (!done) {
            call(202, address, 129, 3);
            SwitchToThread();
        }
    });
    std::vector<std::thread> racers;
    for (int i = 0; i < 4; ++i)
        racers.emplace_back([&] {
            for (int round = 0; round < 100; ++round) {
                int64_t answer = call(202, address, 128, 0, arg(&tiny));
                CHECK(answer == 0 || answer == -110);
            }
        });
    for (auto& thread : racers) thread.join();
    done = true;
    waker.join();
    CHECK(call(202, address, 129, 100) == 0);
}

void test_time() {
    for (uint64_t clock : {0, 1, 2, 3, 4, 5, 6, 7}) {
        Spec resolution = {};
        CHECK(call(229, clock, arg(&resolution)) == 0);
        CHECK(resolution.seconds == 0 && resolution.nanoseconds > 0 && resolution.nanoseconds < 20000000);
        CHECK(call(229, clock, 0) == 0);
        int64_t first = now(clock);
        CHECK(now(clock) >= first);
    }
    Spec time = {};
    CHECK(call(228, 100, arg(&time)) == -22);
    CHECK(call(228, 0, 0) == -14);
    CHECK(call(229, 100, 0) == -22);

    int64_t seconds = now(0) / 1000000000;
    CHECK(seconds > 1700000000);
    Spec value = {};
    uint32_t zone[2] = {1, 1};
    CHECK(call(96, arg(&value), arg(zone)) == 0);
    CHECK(value.seconds - seconds <= 1 && value.nanoseconds < 1000000);
    CHECK(zone[0] == 0 && zone[1] == 0);
    CHECK(call(96, 0, 0) == 0);
    int64_t stored = 0;
    CHECK(call(201, arg(&stored)) == stored && stored - seconds <= 1);

    Spec nap = {0, 20000000}, bad = {-1, 0}, zero = {0, 0}, left = {7, 7};
    int64_t start = now(1);
    CHECK(call(35, arg(&nap), arg(&left)) == 0);
    int64_t took = now(1) - start;
    CHECK(took >= 20000000 && took < 500000000);
    CHECK(left.seconds == 7);
    CHECK(call(35, arg(&zero)) == 0);
    CHECK(call(35, arg(&bad)) == -22);
    CHECK(call(35, 0) == -14);

    for (uint64_t clock : {1ull, 0ull}) {
        int64_t deadline = now(clock) + 20000000;
        Spec absolute = {deadline / 1000000000, deadline % 1000000000};
        CHECK(call(230, clock, 1, arg(&absolute)) == 0);
        CHECK(now(clock) >= deadline);
        CHECK(call(230, clock, 0, arg(&nap)) == 0);
    }
    CHECK(call(230, 3, 0, arg(&nap)) == -22);
    CHECK(call(24) == 0);
}

void test_random_and_processors() {
    std::vector<uint8_t> one(65536, 0), two(65536, 0);
    CHECK(call(318, arg(one.data()), one.size(), 0) == 65536);
    CHECK(call(318, arg(two.data()), two.size(), 1) == 65536);
    CHECK(one != two);
    CHECK(call(318, 0, 0, 0) == 0);
    CHECK(call(318, 0, 8, 0) == -14);
    CHECK(call(318, arg(one.data()), 8, 8) == -22);

    uint8_t mask[1024];
    std::memset(mask, 0xff, sizeof mask);
    int64_t size = call(204, 0, sizeof mask, arg(mask));
    CHECK(size >= 8 && size % 8 == 0);
    int found = 0;
    for (int64_t i = 0; i < size; ++i)
        for (int bit = 0; bit < 8; ++bit) found += (mask[i] >> bit) & 1;
    CHECK(found >= 1 && found <= static_cast<int>(GetActiveProcessorCount(ALL_PROCESSOR_GROUPS)));
    CHECK(call(204, 0, 0, arg(mask)) == -22);
    CHECK(call(204, 0, 12, arg(mask)) == -22);
    CHECK(call(204, 1, sizeof mask, arg(mask)) == -38);

    uint32_t processor = ~0u, node = ~0u;
    CHECK(call(309, arg(&processor), arg(&node)) == 0);
    CHECK(processor < GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) && node != ~0u);
    std::printf("processors: %d\n", found);
}

} // namespace

int main() {
    struct { const char* name; void (*run)(); } tests[] = {
        {"unhandled", test_unhandled}, {"mapping", test_mapping},
        {"partial unmap", test_partial_unmap}, {"remap", test_remap}, {"advise", test_advise},
        {"sparse", test_sparse},
        {"concurrent memory", test_concurrent_memory}, {"futex", test_futex}, {"time", test_time},
        {"random and processors", test_random_and_processors},
    };
    for (const auto& test : tests) {
        std::printf("-- %s\n", test.name);
        std::fflush(stdout);
        test.run();
    }
    std::printf("%d checks, %d failures\n", checks.load(), failures.load());
    return failures ? 1 : 0;
}
