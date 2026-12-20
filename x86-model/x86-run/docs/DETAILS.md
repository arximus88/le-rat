# Details of a run

## What the runner chooses

- Whole instructions run at once and stores go straight to memory (`X86Run/Run/Engine/Burst`). The kernel takes its usual paths (`X86Run/Run/Engine/Pick`).
- A process has at most `--threads` threads and children of `vfork` at a time; beyond that `clone` fails with EAGAIN. They run on one processor that reports this machine's features, less those in `X86Run/Run/Host/Processor` and, without `--amx`, AMX. Saving tile data for a handler stops the run. `sched_getaffinity` reports `--cpus` processors, and `sched_getcpu` any of them. `/sys` and `/proc` show the host's processors, so a thread for each may pass the limit. Hundreds of threads that wait in calls to the host slow the run.
- Results that the manuals leave undefined draw from the seed, or with `--chip` are those measured on this kind of processor, as estimates always are. On a family that `Chip/Chip` does not list, `--chip` changes nothing, and estimates such as RCPPS give the exact result.
- Linux has its usual `Settings`, whatever the host. So calls that are newer than Linux 6.18 fail with ENOSYS. Arguments and environment may fill a quarter of `--stack`, from 128 KiB up to 6 MiB.
- The guest gets this machine's vDSO (`X86Run/Run/Engine/Vdso`). The auxiliary vector gives the size of `rseq` as Linux 7.0 does, whatever the host.
- RDTSC counts the steps of the run, and RDRAND and `AT_RANDOM` draw from the seed. RDRAND never fails.
- Frames of handlers have only x87 and SSE state, so a stack that is too small natively may be enough.
- Eighteen calls for optional parts of Linux, such as `io_uring_setup`, fail with ENOSYS (`refusedCalls` in `X86Run/Run/Main`). The model covers some: those on System V shared memory and on keys, `semget`, `msgget` and `mq_open`. The guest starts with `no_new_privs`, and its filters are not checked when they are added, nor shown by `PR_GET_SECCOMP`, and do not bar strict mode. Other calls, commands and flags that the model leaves out stop the run, as do `recvmmsg` with a time limit, most batches of no messages and access modes that POSIX lacks.
- Mappings lie a few pages apart from a random place between 42 and 59 TiB up, or at free hints. Unmapped or discarded memory is not reclaimed (so servers grow without end), but its addresses are used again. Calls on a range of more than 16 GiB, other than `munmap`, are refused, as is an `mremap` to that size that needs a new place chosen. So sanitizers that reserve shadow memory do not start.
- A mapping, or a call on a range, costs time and memory by its size, even if untouched. Finding a place costs time by what is mapped. A shared mapping, or one of a file in the box, costs time at every call to the host.
- Two runs with one seed are the same if the inputs and the host's replies are, and no thread runs while another waits for time, for another process or for a contested event.

## What the guest can reach

| What | Access |
|---|---|
| Files | It can read, lock and watch any file its user can, and write in the box. That may disturb programs that share a pipe or memory by name. It cannot read what is made or mounted just below `/` after the start, as by an automounter, nor follow the links of other processes in `/proc`. |
| Descriptors | It can use those it inherits or is sent, send its own, and open again the regular files behind 1 and 2, if they have names. It can open its pipes and memfds again in any mode, so a shell that reads the same pipe runs what it writes there. The runner keeps descriptor 2 open. |
| `/dev` | Normally only `null`, `full`, `zero`, `random`, `urandom` and files in `shm`, so not a terminal, even as `/dev/stdin`. Devices found elsewhere, as in a chroot, count as files, and such a terminal may be adopted and hung up. If `/dev` or a folder above it, even outside a chroot, is mounted again just below `/`, all of `/dev` can be read. |
| Other programs | It has no capabilities and normally cannot send them signals. What it leaves in the box, prints to a terminal or sets there may still affect them. The checks of `confine.c` are not atomic with the call. |
| Sockets | Only pairs and descriptors it inherits or is sent, on which it cannot name or accept a peer or set protocol options. A datagram socket with no living peer still receives from anyone. |
| With `--net` | It can listen on and reach any IPv4 or IPv6 address, this machine's included, use `NETLINK_ROUTE`, `SIOCGIFCONF` and `SIOCETHTOOL`, share the ports of its user's servers where they allow it, reach any Unix socket whose path its user may open, and listen on paths in the box and on abstract names. It can then send out whatever it can read, and a service it reaches may act for it outside the box. It may make Linux load modules. In a network namespace that its user owns it has all rights over the network. |
| Disk, memory, processes, time | Not limited, nor is what Linux counts by user. A call takes over 30 bytes of memory for each byte of its buffers. Each process takes 7 host threads more than `--threads` and a System V segment. |

Older kernels confine less. Before Linux 6.10 `ioctl` works on devices outside `/dev`. Before 6.12:

- It is `confine.c` that keeps signals to guests, by a check just before the call.
- A group is signalled one guest at a time. That and `pidfd_send_signal` need a free descriptor and a matching `/proc`. The latter refuses folders of `/proc` and a group whose leader was collected.
- A guest that has crashed may count as one only for its parent, and `PR_SET_DUMPABLE` does nothing.
- With `--net` any abstract name can be reached.

## Main differences from a native run

- A transfer moves at most 8 MiB, and sends what its buffers held when it began. A structure that Linux fills in part gets its other bytes back as they were then. A covered call to the host with a bad pointer fails at once, unless that is for the bytes to send or receive.
- `sync` and `sched_setaffinity` do nothing, `msync` writes nothing, and locking does not stop `MADV_REMOVE`. These fail:
  - `signalfd`, signals to a group from a descriptor, `pidfd_send_signal` with details, `F_SETSIG`, `F_SETOWN_EX`, `F_NOTIFY`, leases,
  - watching devices, pipes and broken links,
  - changing extended attributes or flags of files, setting set-ID bits, `utime`, `utimes`, `futimesat`, hints on writes,
  - `PROCMAP_QUERY`, `FS_IOC_FIEMAP`, part of `PR_SET_MM`, `PR_SCHED_CORE`, `PR_SET_MDWE`, `syslog`, `statmount`, `listmount`, `pidfd_getfd`, `process_vm_readv`, `process_vm_writev`,
  - new rules of Landlock, making or joining namespaces, mounting, changing network interfaces or ARP entries by `ioctl`, changing the filter of a shared port, making packet or vsock sockets, setting options of packet sockets, real-time policies, System V semaphores, message queues, `MAP_HUGETLB`, a limit below two descriptors.
- Priorities and `/proc/self` describe the stand-in. But `readlink` and `execve` of `exe` by its full path find the guest's file, and `open` or `openat` of `/proc/self/maps` lists addresses and rights up to the stack, with no files, and takes time and memory in proportion to the mapped pages.
- `RLIMIT_NPROC` does not bind threads, and a low one makes `execve` fail.
- Calls on priorities and scheduling act on the caller, whatever process they name. A refused `sched_setattr` stores no size. The parent of the first process is the runner. The process ID, children, parent-death signal and child-subreaper setting of the `x86-run` process, and the signals that it sent itself and that are still pending, stay with the runner and do not pass to the guest. Seccomp filters on the runner see only the calls that it makes to the host. The first thread starts with the runner's name, and a thread can name only itself. Securebits and the policies for memory and its errors do not pass to new threads, and `execve` leaves them.
- The table of segment descriptors has seven entries: LSL, LAR, VERR and VERW stop the run at entries 1 to 6 and find nothing elsewhere, SGDT gives a fixed address and STR zero.
- `mbind` is not passed to the host, so `get_mempolicy` by address tells the default policy.
- The stack never lacks the memory to grow, so under a vast limit a wild pointer may work. The stack's limit is `--stack`, even above the hard limit. It may pass its limit after a call that may have split it. A process knows only its own limits and its children's. Those on data and address space are only noted, and so is the personality, but for `ADDR_NO_RANDOMIZE` without `ADDR_COMPAT_LAYOUT`, under which mappings go down from below the stack. `kill` and `tkill` find only the first thread of another guest, and `kcmp` and `F_SETOWN` only first threads.
- Timers count the processor time of the runner, but clocks and usage report that of the stand-in, which the limit on processor time counts too. Their signals for the process, and the one for the death of a parent, name the first thread. The thread or process that a timer names is not checked.
- Signals sent to a stand-in or the first runner reach the guest, except signals 16, 32 and 33 and those that would stop it. One sent to their process group comes once, unless more than 64 are queued. In one queued by another process, the error number is read as the thread to aim at, padding is lost, and the code of a timer is believed. Faults and SIGABRT act on the runner, and job control on it and its copies while their group has the terminal.
- Mapped files are compared with the guest's copies only at system calls, so atomic instructions do not work with other programs, and `futex_waitv` and `futex` commands that change a word stop the run there. Private mappings of files outside the box miss what other processes write, and read-only shared ones are not compared at `clock_gettime`. Guests of one run that may store to such files take turns. `sem_open` needs `--box /dev/shm`. The run may be killed if another process shortens such a file, and stalls while a call waits for a lease on one.
- A process normally stops only by sending itself SIGSTOP, and its parent is not told. So a read of the terminal by a background process fails with EIO, where Linux would stop the process. `ioctl` does not adopt, resize, hold, inject keystrokes into, lock or switch a terminal or send a break, except through its settings.
- A child that the runner has to stop ends with status 125. Children may outlive the first runner. `clone` fails with `CLONE_FS`, `CLONE_FILES`, `CLONE_PARENT`, new namespaces, a control group or an exit signal other than SIGCHLD, and `unshare` among several threads or with flags other than `CLONE_FS`, `CLONE_FILES` and `CLONE_SYSVSEM`. SIGKILL leaves robust locks held.
- A child of `vfork` cannot fork or map files or shared memory, and its next program cannot change the timers it set. Its parent ends or starts its next program only after it gives the address space back, so the run stops if the child then waits for anything but a timeout. SIGKILL for the parent kills it too.
- `execve` ignores set-ID bits, does not rename the thread, forgets the children in `Family` that are still in the model and needs a free descriptor. The file must be readable, and may be open for writing. 32-bit programs are refused.
