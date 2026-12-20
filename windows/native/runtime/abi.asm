; Rattle x86-64 call boundaries for Windows x64.
; The linker resolves every entry and continuation in the finished PE.
option casemap:none
EXTERN rattle_boot:NEAR
EXTERN win_service:NEAR
PUBLIC win_enter, win_dispatch, win_spawn, win_run_child

.code

; wmain owns all input storage until process termination. Keep the thread's
; fully committed Windows stack.  r13 is the lower bound plus the host reserve.
win_enter PROC
    mov r13, rcx
    mov r12, rdx
    and rsp, -16
    jmp rattle_boot
win_enter ENDP

; Rattle Spawn takes a descriptor, *mut u8 and a size in rdi, rsi, rdx.
win_spawn PROC
    mov eax, 65536
    lea r11, spawn_return
    jmp win_dispatch
spawn_return:
    ret
win_spawn ENDP

; eax is the operation number and r11 the return PC. The call site is a
; jump since the caller may keep live data below rsp in its 128-byte red zone.
; rdi, rsi, rdx, r10, r8, r9 become parameters 2..7 of a normal Win64 call.
win_dispatch PROC
    lea rsp, [rsp-128]
    pushfq
    push r11
    push r10
    push r9
    push r8
    push rdx
    push rcx
    push rbx
    mov rbx, rsp
    and rsp, -16
    sub rsp, 160
    mov [rsp+32], r10
    mov [rsp+40], r8
    mov [rsp+48], r9
    movdqu [rsp+64], xmm0
    movdqu [rsp+80], xmm1
    movdqu [rsp+96], xmm2
    movdqu [rsp+112], xmm3
    movdqu [rsp+128], xmm4
    movdqu [rsp+144], xmm5
    mov r9, rdx
    mov r8, rsi
    mov rdx, rdi
    mov ecx, eax
    cld
    call win_service
    movdqu xmm0, [rsp+64]
    movdqu xmm1, [rsp+80]
    movdqu xmm2, [rsp+96]
    movdqu xmm3, [rsp+112]
    movdqu xmm4, [rsp+128]
    movdqu xmm5, [rsp+144]
    mov rsp, rbx
    pop rbx
    pop rcx
    pop rdx
    pop r8
    pop r9
    pop r10
    pop r11
    popfq
    lea rsp, [rsp+128]
    jmp r11
win_dispatch ENDP

; Native Windows thread -> Rattle descriptor call. Preserve the complete
; nonvolatile Win64 register set including XMM6..XMM15.
win_run_child PROC
    push rbp
    push rbx
    push rsi
    push rdi
    push r12
    push r13
    push r14
    push r15
    sub rsp, 168
    movdqu [rsp], xmm6
    movdqu [rsp+16], xmm7
    movdqu [rsp+32], xmm8
    movdqu [rsp+48], xmm9
    movdqu [rsp+64], xmm10
    movdqu [rsp+80], xmm11
    movdqu [rsp+96], xmm12
    movdqu [rsp+112], xmm13
    movdqu [rsp+128], xmm14
    movdqu [rsp+144], xmm15
    mov r10, rcx
    mov rdi, rdx
    mov r15, r8
    mov r14, r9
    xor ebp, ebp
    call qword ptr [r10-8]
    movdqu xmm6, [rsp]
    movdqu xmm7, [rsp+16]
    movdqu xmm8, [rsp+32]
    movdqu xmm9, [rsp+48]
    movdqu xmm10, [rsp+64]
    movdqu xmm11, [rsp+80]
    movdqu xmm12, [rsp+96]
    movdqu xmm13, [rsp+112]
    movdqu xmm14, [rsp+128]
    movdqu xmm15, [rsp+144]
    add rsp, 168
    pop r15
    pop r14
    pop r13
    pop r12
    pop rdi
    pop rsi
    pop rbx
    pop rbp
    ret
win_run_child ENDP
END

