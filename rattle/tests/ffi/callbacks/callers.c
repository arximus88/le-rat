// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

// Calls back on several kinds of thread and stack.

#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <ucontext.h>

typedef uint64_t (*Callback)(uint64_t);

static _Atomic uint64_t dropped;

uint64_t add_to_dropped(uint64_t amount) { return dropped += amount; }

// It has values of its own in the registers that a callee must keep.
uint64_t call_here(Callback callback, uint64_t argument) {
    register uint64_t a __asm__("rbx") = 1, b __asm__("r12") = 2, c __asm__("r13") = 3;
    register uint64_t d __asm__("r14") = 4, e __asm__("r15") = 5;

    __asm__ volatile("" : "+r"(a), "+r"(b), "+r"(c), "+r"(d), "+r"(e));
    uint64_t result = callback(argument);
    __asm__ volatile("" : "+r"(a), "+r"(b), "+r"(c), "+r"(d), "+r"(e));

    if (a != 1 || b != 2 || c != 3 || d != 4 || e != 5) abort();
    return result;
}

static void *call_twice(void *callback) {
    call_here(callback, 1);
    return (void *)call_here(callback, 2);
}

uint64_t call_twice_on_new_thread(Callback callback) {
    pthread_attr_t small;
    pthread_attr_init(&small);
    pthread_attr_setstacksize(&small, 32768);

    pthread_t thread;
    void *result;
    if (pthread_create(&thread, &small, call_twice, callback) || pthread_join(thread, &result)) abort();
    return (uint64_t)result;
}

static void call_one_time(void *callback) { call_here(callback, 1); }

void call_as_this_thread_ends(Callback callback) {
    pthread_key_t key;
    if (pthread_key_create(&key, call_one_time) || pthread_setspecific(key, callback)) abort();
}

static ucontext_t scheduler, coroutines[2];
static char stacks[2][32768];
static Callback body;
static uint64_t total;

static void run_coroutine(int index) {
    uint64_t result = call_here(body, index);
    total += result;
}

void suspend(uint64_t index) { swapcontext(&coroutines[index], &scheduler); }

// Each call suspends once, so the first to start is also the first to return.
uint64_t call_on_two_coroutines(Callback callback) {
    body = callback;
    total = 0;
    for (int index = 0; index < 2; index++) {
        getcontext(&coroutines[index]);
        coroutines[index].uc_stack = (stack_t){.ss_sp = stacks[index], .ss_size = sizeof stacks[index]};
        coroutines[index].uc_link = &scheduler;
        makecontext(&coroutines[index], (void (*)(void))run_coroutine, 1, index);
    }
    for (int turn = 0; turn < 4; turn++) swapcontext(&scheduler, &coroutines[turn % 2]);
    return total;
}
