/* Runs before the kernel, straight from the phone's bootloader.
 *
 * 1. Makes the bootloader come back to us after a crash, and starts the hardware
 *    watchdog, so a frozen kernel restarts the phone.
 * 2. Silences the bootloader's timers, which would crash the new kernel, and
 *    starts the one the processor's own timer depends on.
 * 3. Turns on the USB clocks, as there is no clock driver for this chip yet.
 * 4. Paints a bar at the top of the screen, as a sign of life.
 * 5. Starts the real kernel that follows, with our own device tree.
 *
 * The bootloader insists on finding a device tree it knows behind the kernel.
 * So the stock one goes last and "end" below points to it, but we ignore it.
 */
	.arch armv7-a
	.arm
	.section .text
	.globl _start
_start:
	.rept 8
	nop
	.endr
	b	start
	.word	0x016f2818		/* "this is an ARM Linux kernel" */
	.word	0
	.word	STOCK_DTB_OFFSET

start:
	cpsid	aif
	/* After a watchdog restart the bootloader saves a crash dump and starts Android.
	 * These four bytes, "\0ELF", tell it that the kernel has already saved one. Then
	 * it starts as usual, so the note in "para" brings our system back. */
	ldr	r4, =0x83ff0000
	ldr	r5, =0x464c4500
	str	r5, [r4]
	dsb
	ldr	r4, =0x10007000		/* watchdog */
	ldr	r5, =((WATCHDOG_SECONDS * 64) << 5) | 0x8
	str	r5, [r4, #4]		/* time limit */
	ldr	r5, =0x1971
	str	r5, [r4, #8]		/* start counting from zero */
	ldr	r5, =0x22000015		/* on, reset the whole phone, no button needed */
	str	r5, [r4, #0]
	dsb

	ldr	r4, =0x10008000		/* timers the bootloader left running */
	mov	r5, #0
	str	r5, [r4, #0x00]		/* no more signals */
	str	r5, [r4, #0x10]		/* stop timer 1 */
	str	r5, [r4, #0x20]		/* stop timer 2 */
	mov	r5, #0x3f
	str	r5, [r4, #0x08]		/* forget signals already sent */
	mov	r5, #0
	str	r5, [r4, #0x64]		/* timer 6: 13 MHz */
	mov	r5, #0x31
	str	r5, [r4, #0x60]		/* run freely; it drives the processor's own timer */

	ldr	r4, =0x10018140		/* USB clocks: 48 MHz sources on */
	ldr	r5, [r4]
	orr	r5, r5, #0x30000000
	str	r5, [r4]
	ldr	r4, =0x10000084		/* and the gate of the USB controller open */
	mov	r5, #0x2000
	str	r5, [r4]

#ifdef COLD_USB
	/* For a test: leave the USB PHY as the bootloader does when it starts without a cable */
	ldr	r4, =0x11110800
	ldr	r5, [r4, #0x6c]
	bic	r5, r5, #0x3f00		/* nothing forced */
	bic	r5, r5, #0x2c
	orr	r5, r5, #0x10
	str	r5, [r4, #0x6c]
	ldr	r5, [r4, #0x68]
	ldr	r6, =0x00be00d4		/* saving power, as in usb_phy_savecurrent() */
	orr	r5, r5, r6
	str	r5, [r4, #0x68]
#endif

	/* The bootloader's reason for this start, as eight digits for the kernel's command line:
	 * 1 the watchdog, 2 a restart by software or a panic, 0x20 too hot. Linux reuses that memory. */
	ldr	r4, =0x83f00040
	ldr	r5, [r4]
	ldr	r4, =RESET_DIGITS
	adr	r6, _start
	add	r4, r4, r6
	mov	r6, #8
1:	mov	r5, r5, ror #28		/* the highest digit comes first */
	and	r7, r5, #15
	cmp	r7, #10
	addlt	r7, r7, #'0'
	addge	r7, r7, #'a' - 10
	strb	r7, [r4], #1
	subs	r6, r6, #1
	bne	1b
	dsb

	ldr	r4, =0x83f10000		/* wipe the crash log, so we never read an old one */
	mov	r5, #0
	str	r5, [r4]
	dsb

	ldr	r4, =0xbf500000		/* screen memory set up by the bootloader */
	ldr	r5, =2176 * 40		/* 40 lines */
	ldr	r6, =0xff00ff00		/* green */
1:	str	r6, [r4], #4
	subs	r5, r5, #4
	bne	1b
	dsb

	/* The display chip stacks three pictures: ours at the bottom, then two with the
	 * bootloader's logo and text. Turn those off, but only between two frames:
	 * doing it in the middle of one stops the display. */
	ldr	r4, =0x14007000
	bl	frame_end
	moveq	r5, #1
	streq	r5, [r4, #0x2c]		/* show only the bottom picture */
	bleq	frame_end
	moveq	r5, #0
	streq	r5, [r4, #0xe0]		/* and stop reading the other two from memory */
	streq	r5, [r4, #0x100]
	dsb

#ifdef FREEZE
2:	b	2b
#else
	mov	r0, #0
	mvn	r1, #0
	mov	r2, #0			/* the kernel finds its device tree behind itself */
	b	kernel
#endif

/* Wait for the display to finish a frame. "Equal" means it did; otherwise it never
 * came, and we leave the display alone. */
frame_end:
	mov	r5, #0
	str	r5, [r4, #8]		/* forget earlier signals */
	dsb
	ldr	r6, =1000000		/* tries, well over one frame */
1:	ldr	r5, [r4, #8]
	and	r5, r5, #2
	cmp	r5, #2
	bxeq	lr
	subs	r6, r6, #1
	bne	1b
	cmp	r6, #1			/* not equal */
	bx	lr
	.ltorg
	.balign 4096
kernel:
