// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Windows grows a stack one guard page at a time, so a frame of more than a page has to touch its pages from the
// top down. This makes a stack like that: the pages below the caller are marked as no access, and a handler for
// the fault lets the page in and notes it, as the guard page does. The call below needs a frame of ten pages.
#define _GNU_SOURCE
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>
#define MS __attribute__((ms_abi))
#define PAGE 4096UL

typedef struct { uint8_t b[40000]; } Big;
static Big big;

Big *big_pointer(void) { return &big; }
MS uint64_t take_big(Big s) { return s.b[0] + s.b[39999]; }

// Rattle's.
uint64_t r_call_big(void);

static uintptr_t pages[256];
static int faults;
static char altstack[64 * 1024];

static void on_fault(int sig, siginfo_t *info, void *context) {
    uintptr_t page = (uintptr_t)info->si_addr & ~(PAGE - 1);
    if (faults < 256) pages[faults++] = page;
    mprotect((void *)page, PAGE, PROT_READ | PROT_WRITE);
}

// Writes into 100 pages below the frame, so that they are there to mark.
static __attribute__((noinline)) void commit_below(void) {
    volatile char space[100 * PAGE];
    for (int i = 0; i < 100; i++) space[i * PAGE] = 0;
}

uint64_t guarded(void) {
    big.b[0] = 1;
    big.b[39999] = 2;
    commit_below();

    stack_t alt = {.ss_sp = altstack, .ss_size = sizeof altstack};
    struct sigaction action, before;
    memset(&action, 0, sizeof action);
    action.sa_sigaction = on_fault;
    action.sa_flags = SA_SIGINFO | SA_ONSTACK | SA_NODEFER;
    sigaltstack(&alt, NULL);
    sigaction(SIGSEGV, &action, &before);

    // Fourteen pages stay open below this frame: Rattle's own function makes a copy of the value, which takes ten.
    uintptr_t top = ((uintptr_t)__builtin_frame_address(0) & ~(PAGE - 1)) - 14 * PAGE;
    uintptr_t bottom = top - 70 * PAGE;
    mprotect((void *)bottom, top - bottom, PROT_NONE);
    faults = 0;
    uint64_t answer = r_call_big();
    // Whatever page is left closed is opened again.
    mprotect((void *)bottom, top - bottom, PROT_READ | PROT_WRITE);
    sigaction(SIGSEGV, &before, NULL);

    uint64_t bad = 0;
    if (answer != 3) { printf("C: take_big gave %lu, wanted 3\n", (unsigned long)answer); bad++; }
    if (faults < 3) { printf("C: the frame touched only %d closed pages\n", faults); bad++; }
    for (int i = 1; i < faults; i++) {
        if (pages[i] != pages[i - 1] - PAGE) {
            printf("C: page %d of the frame came after page %d, not just below it\n", i, i - 1);
            for (int j = 0; j < faults; j++) printf("C:   fault %d: page %lx\n", j, (unsigned long)(pages[j] / PAGE));
            bad++;
            break;
        }
    }
    return bad;
}

// ---- Nothing below `rsp`. Windows may change what lies there at any time, so an adapter may neither write nor read
// below `rsp`, and has to move it first. Here the page under the return address is closed, and each access to it that
// lies below `rsp` and is made by an adapter is counted: those of the export, and those of the call that Rattle's
// function makes to `mark_entered`. Each access to the page is stepped over alone, so none goes unseen. This calls
// the function as Windows code does, with five arguments.
uint64_t call_at(uint64_t (*fn)(void), uintptr_t sp);
__asm__(
    ".text\n.globl call_at\n.type call_at, @function\ncall_at:\n"
    "push %rbx\n push %rbp\n mov %rsp, %rbp\n"
    "mov %rdi, %rax\n mov %rsi, %rsp\n"
    "movq $5, 32(%rsp)\n mov $1, %ecx\n mov $2, %edx\n mov $3, %r8d\n mov $4, %r9d\n"
    "call *%rax\n"
    "mov %rbp, %rsp\n pop %rbp\n pop %rbx\n ret\n");

MS uint64_t r_below(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);

static int below;
static uintptr_t watched;
static uintptr_t culprits[32];

MS void mark_entered(void) {}

// Only the adapters are held to the rule: Rattle's own code, the runtime, the test's C code and the C library may use
// the red zone, as they do for System V. An adapter is a symbol of the program whose name has `adapter` in it, so this
// reads the program's symbol table, which its linker leaves in. If it can't, or if it finds no access of an adapter at
// all, the test fails: a filter that matches nothing must not pass.
#include <elf.h>
#include <stdlib.h>
#ifndef SYMBOLS_FROM
#define SYMBOLS_FROM "/proc/self/exe"
#endif
#ifndef ADAPTER_NAME
#define ADAPTER_NAME "adapter"
#endif
static Elf64_Sym *symbols;
static size_t symbol_count;
static const char *symbol_names;
// The table has the addresses that the linker chose. A position-independent program, as a C linker makes by default,
// runs elsewhere: `moved_by` further up, which is where this function is now minus where the table has it.
static uintptr_t moved_by;
void win64_probe_anchor(void) {}

static int load_symbols(void) {
    FILE *file = fopen(SYMBOLS_FROM, "rb");
    if (!file) return 0;
    fseek(file, 0, SEEK_END);
    long size = ftell(file);
    fseek(file, 0, SEEK_SET);
    char *image = malloc(size);
    if (!image || fread(image, 1, size, file) != (size_t)size) return 0;
    fclose(file);
    Elf64_Ehdr *header = (Elf64_Ehdr *)image;
    Elf64_Shdr *sections = (Elf64_Shdr *)(image + header->e_shoff);
    for (int k = 0; k < header->e_shnum; k++) {
        if (sections[k].sh_type == SHT_SYMTAB) {
            symbols = (Elf64_Sym *)(image + sections[k].sh_offset);
            symbol_count = sections[k].sh_size / sizeof(Elf64_Sym);
            symbol_names = image + sections[sections[k].sh_link].sh_offset;
        }
    }
    for (size_t k = 0; k < symbol_count; k++) {
        if (strcmp(symbol_names + symbols[k].st_name, "win64_probe_anchor") == 0) {
            moved_by = (uintptr_t)win64_probe_anchor - symbols[k].st_value;
            return 1;
        }
    }
    return 0;
}

static int in_adapter(uintptr_t rip) {
    const Elf64_Sym *best = NULL;
    rip -= moved_by;
    for (size_t k = 0; k < symbol_count; k++) {
        if (symbols[k].st_value && symbols[k].st_value <= rip && ELF64_ST_TYPE(symbols[k].st_info) != STT_SECTION &&
            ELF64_ST_TYPE(symbols[k].st_info) != STT_FILE && (!best || symbols[k].st_value > best->st_value))
            best = &symbols[k];
    }
    return best && strstr(symbol_names + best->st_name, ADAPTER_NAME) != NULL;
}

static int attributed;

// A write into the closed page is let through for one instruction, and then the page is closed again, so that
// each write is seen, whichever is first. A call or a push writes the word under `rsp` as it moves `rsp`, which
// is no fault.
static void on_write(int sig, siginfo_t *info, void *context) {
    ucontext_t *uc = context;
    int write = (uc->uc_mcontext.gregs[REG_ERR] & 2) != 0;
    uintptr_t address = (uintptr_t)info->si_addr, rsp = (uintptr_t)uc->uc_mcontext.gregs[REG_RSP];
    // A read below `rsp` is no better than a write: Windows may have changed the word since. Only a call or a push
    // writes at `rsp - 8`.
    int lower = write ? address + 8 < rsp : address < rsp;
    int adapter = in_adapter(uc->uc_mcontext.gregs[REG_RIP]);
    // Whether it is allowed or not: the `call` of the shim writes at `rsp - 8`, which is.
    if (adapter) attributed++;
    if (lower && adapter) {
        if (below < 32) culprits[below] = uc->uc_mcontext.gregs[REG_RIP];
        below++;
    }
    mprotect((void *)watched, PAGE, PROT_READ | PROT_WRITE);
    uc->uc_mcontext.gregs[REG_EFL] |= 0x100;
}

static void on_step(int sig, siginfo_t *info, void *context) {
    ucontext_t *uc = context;
    mprotect((void *)watched, PAGE, PROT_NONE);
    uc->uc_mcontext.gregs[REG_EFL] &= ~0x100UL;
}

uint64_t below_rsp(void) {
    if (!load_symbols()) {
        printf("C: no symbol table with `win64_probe_anchor` in %s, so the test can't tell which code is an adapter's\n", SYMBOLS_FROM);
        return 1;
    }
    commit_below();
    attributed = 0;
    stack_t alt = {.ss_sp = altstack, .ss_size = sizeof altstack};
    struct sigaction action, step, before, before_step;
    memset(&action, 0, sizeof action);
    action.sa_sigaction = on_write;
    action.sa_flags = SA_SIGINFO | SA_ONSTACK | SA_NODEFER;
    step = action;
    step.sa_sigaction = on_step;
    sigaltstack(&alt, NULL);
    sigaction(SIGSEGV, &action, &before);
    sigaction(SIGTRAP, &step, &before_step);

    // `call_at` puts the return address 8 bytes above this page, which is closed.
    uintptr_t page = ((uintptr_t)__builtin_frame_address(0) & ~(PAGE - 1)) - 30 * PAGE;
    watched = page - PAGE;
    mprotect((void *)watched, PAGE, PROT_NONE);
    below = 0;
    uint64_t answer = call_at((uint64_t (*)(void))r_below, page + 16);
    mprotect((void *)watched, PAGE, PROT_READ | PROT_WRITE);
    sigaction(SIGSEGV, &before, NULL);
    sigaction(SIGTRAP, &before_step, NULL);

    uint64_t bad = 0;
    if (attributed == 0) {
        printf("C: no access to the closed page was made by a symbol with \"%s\" in its name, so the test saw nothing\n", ADAPTER_NAME);
        bad++;
    }
    if (answer != 15) { printf("C: r_below gave %lu, wanted 15\n", (unsigned long)answer); bad++; }
    if (below != 0) {
        printf("C: the adapter used the memory below rsp %d times, at:\n", below);
        for (int i = 0; i < below && i < 32; i++) printf("C:   %lx, %lx past r_below\n", (unsigned long)culprits[i], (unsigned long)(culprits[i] - (uintptr_t)r_below));
        bad++;
    }
    return bad;
}
