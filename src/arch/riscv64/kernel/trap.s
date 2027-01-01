// RISC-V supervisor-mode trap vector.
//
// The kernel runs in S-mode and the M-mode shim in `start.s` delegates all
// traps to S-mode, so they are delivered here through `stvec` (direct mode).
// On entry the full integer context is saved onto the kernel stack of the
// current task, the Rust dispatcher `handle_trap(frame)` is called, and finally
// the context is restored and the trap returns with `sret`.
//
// RISC-V doesn't switch the stack on a trap (x86 loads it from the TSS), so a
// trap from U-mode starts with the stack pointer of the user. `sscratch` tells
// us where the trap comes from:
//   - U-mode: sscratch = top of the task's kernel stack
//   - S-mode: sscratch = 0, we are already on a kernel stack
//
// Frame layout (30 general purpose registers + sepc + sstatus + sp + padding =
// 272 bytes, 16-byte aligned). x0 (zero) is not saved.

.equ FRAME_SIZE, 272
.equ SSTATUS_SPP, 1 << 8

.section .text
.balign 4
.global trap_entry
trap_entry:
	csrrw	sp, sscratch, sp
	bnez	sp, 1f
	csrr	sp, sscratch   // trap from S-mode: keep the current stack
1:
	// sscratch contains now in both cases the interrupted stack pointer
	addi	sp, sp, -FRAME_SIZE
	sd		x1, 0*8(sp)    // ra
	sd		x3, 1*8(sp)    // gp
	sd		x4, 2*8(sp)    // tp
	sd		x5, 3*8(sp)    // t0
	sd		x6, 4*8(sp)    // t1
	sd		x7, 5*8(sp)    // t2
	sd		x8, 6*8(sp)    // s0
	sd		x9, 7*8(sp)    // s1
	sd		x10, 8*8(sp)   // a0
	sd		x11, 9*8(sp)   // a1
	sd		x12, 10*8(sp)  // a2
	sd		x13, 11*8(sp)  // a3
	sd		x14, 12*8(sp)  // a4
	sd		x15, 13*8(sp)  // a5
	sd		x16, 14*8(sp)  // a6
	sd		x17, 15*8(sp)  // a7
	sd		x18, 16*8(sp)  // s2
	sd		x19, 17*8(sp)  // s3
	sd		x20, 18*8(sp)  // s4
	sd		x21, 19*8(sp)  // s5
	sd		x22, 20*8(sp)  // s6
	sd		x23, 21*8(sp)  // s7
	sd		x24, 22*8(sp)  // s8
	sd		x25, 23*8(sp)  // s9
	sd		x26, 24*8(sp)  // s10
	sd		x27, 25*8(sp)  // s11
	sd		x28, 26*8(sp)  // t3
	sd		x29, 27*8(sp)  // t4
	sd		x30, 28*8(sp)  // t5
	sd		x31, 29*8(sp)  // t6
	csrr	t0, sepc
	sd		t0, 30*8(sp)
	csrr	t0, sstatus
	sd		t0, 31*8(sp)
	csrr	t0, sscratch
	sd		t0, 32*8(sp)
	csrw	sscratch, zero // from now on, we are in the kernel

	// The user is able to change gp => reload the value of the kernel.
	.option push
	.option norelax
	la		gp, __global_pointer$
	.option pop

	// Call the Rust dispatcher with a pointer to the saved frame.
	mv		a0, sp
	call	{handle_trap}

	// Restore sepc and sstatus first (using t0 as scratch, restored below).
	ld		t0, 31*8(sp)
	csrw	sstatus, t0
	ld		t1, 30*8(sp)
	csrw	sepc, t1

	// Return to U-mode: the next trap has to start on an empty kernel stack.
	andi	t0, t0, SSTATUS_SPP
	bnez	t0, 2f
	addi	t0, sp, FRAME_SIZE
	csrw	sscratch, t0
2:

	ld		x1, 0*8(sp)
	ld		x3, 1*8(sp)
	ld		x4, 2*8(sp)
	ld		x5, 3*8(sp)
	ld		x6, 4*8(sp)
	ld		x7, 5*8(sp)
	ld		x8, 6*8(sp)
	ld		x9, 7*8(sp)
	ld		x10, 8*8(sp)
	ld		x11, 9*8(sp)
	ld		x12, 10*8(sp)
	ld		x13, 11*8(sp)
	ld		x14, 12*8(sp)
	ld		x15, 13*8(sp)
	ld		x16, 14*8(sp)
	ld		x17, 15*8(sp)
	ld		x18, 16*8(sp)
	ld		x19, 17*8(sp)
	ld		x20, 18*8(sp)
	ld		x21, 19*8(sp)
	ld		x22, 20*8(sp)
	ld		x23, 21*8(sp)
	ld		x24, 22*8(sp)
	ld		x25, 23*8(sp)
	ld		x26, 24*8(sp)
	ld		x27, 25*8(sp)
	ld		x28, 26*8(sp)
	ld		x29, 27*8(sp)
	ld		x30, 28*8(sp)
	ld		x31, 29*8(sp)
	ld		sp, 32*8(sp)
	sret

.size	trap_entry, . - trap_entry
.type	trap_entry, function
