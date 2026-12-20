; Immutable runtime prefix linked once by Microsoft LINK.
; The native program linker supplies the image-relative layout fields and the stack's size.
option casemap:none
EXTERN __ImageBase:BYTE
EXTERN win_dispatch:NEAR
EXTERN win_spawn:NEAR
PUBLIC win_local_layout, win_stack_size, rattle_boot, rattle_bounds

.const
ALIGN 8
BYTE 'RATTLE-WIN64-V02'
DD IMAGEREL win_dispatch
DD IMAGEREL win_spawn
program_entry DD 0
program_inputs DD 0
win_local_layout QWORD 0, 0
win_stack_size QWORD 0

.data?
ALIGN 8
rattle_bounds QWORD 6 DUP(?)

.code
rattle_boot PROC
    lea rbx, __ImageBase
    lea rsi, rattle_bounds
    mov edi, program_inputs
    add rdi, rbx
    mov ecx, 6
    rep movsq
    mov eax, program_entry
    add rax, rbx
    jmp rax
rattle_boot ENDP
END

