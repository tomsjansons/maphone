/* Draw a circle wherever the screen is tapped. Any volume button clears it.
 *
 * Draws straight into the framebuffer (/dev/fb0) and reads touches from the
 * kernel's input events. Runs in RAM and touches no storage. */
#include <errno.h>
#include <fcntl.h>
#include <linux/fb.h>
#include <linux/input.h>
#include <linux/kd.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

#define RADIUS 60
#define THICKNESS 8
#define MAX_FINGERS 10

_Static_assert(sizeof(struct input_event) == 16, "must match the 32-bit kernel");

static struct fb_var_screeninfo var;
static struct fb_fix_screeninfo fix;
static uint8_t *pixels;
static int fb;

static uint32_t color(uint32_t rgb)
{
	return ((rgb >> 16 & 255) << var.red.offset) |
	       ((rgb >> 8 & 255) << var.green.offset) |
	       ((rgb & 255) << var.blue.offset) |
	       (var.transp.length ? 255u << var.transp.offset : 0);
}

static void put(int x, int y, uint32_t c)
{
	if (x >= 0 && y >= 0 && x < (int)var.xres && y < (int)var.yres)
		*(uint32_t *)(pixels + y * fix.line_length + x * 4) = c;
}

/* The driver only sends a new picture to the panel when asked to pan. */
static void show(void)
{
	var.yoffset = 0;
	ioctl(fb, FBIOPAN_DISPLAY, &var);	/* fails, and isn't needed, on the new kernel */
}

static void clear(void)
{
	uint32_t c = color(0x101828);
	for (int y = 0; y < (int)var.yres; y++)
		for (int x = 0; x < (int)var.xres; x++)
			put(x, y, c);
	show();
}

static void circle(int cx, int cy, uint32_t c)
{
	int outer = RADIUS * RADIUS, inner = (RADIUS - THICKNESS) * (RADIUS - THICKNESS);
	for (int dy = -RADIUS; dy <= RADIUS; dy++)
		for (int dx = -RADIUS; dx <= RADIUS; dx++) {
			int d = dx * dx + dy * dy;
			if (d <= outer && d >= inner)
				put(cx + dx, cy + dy, c);
		}
	show();
}

/* Take the first device with one of two names: stock kernel, new kernel. */
static int open_input(const char *wanted, const char *other)
{
	for (int i = 0; i < 16; i++) {
		char path[32], name[64] = "";
		snprintf(path, sizeof path, "/dev/input/event%d", i);
		int fd = open(path, O_RDONLY);
		if (fd < 0)
			continue;
		if (ioctl(fd, EVIOCGNAME(sizeof name - 1), name) >= 0 && (!strcmp(name, wanted) || !strcmp(name, other)))
			return fd;
		close(fd);
	}
	fprintf(stderr, "no input device called %s or %s\n", wanted, other);
	return -1;
}

/* Scale a touch coordinate to pixels. */
static int scale(int v, const struct input_absinfo *a, int size)
{
	int range = a->maximum - a->minimum;
	return range > 0 ? (v - a->minimum) * (size - 1) / range : v;
}

static void write_file(const char *path, const char *text)
{
	int fd = open(path, O_WRONLY);
	if (fd < 0)
		return;	/* the stock and the new kernel have different files */
	if (write(fd, text, strlen(text)) < 0)
		perror(path);
	close(fd);
}

static int has_axis(int fd, int axis)
{
	unsigned long bits[ABS_CNT / (8 * sizeof(long)) + 1] = {0};
	return ioctl(fd, EVIOCGBIT(EV_ABS, sizeof bits), bits) >= 0 &&
	       bits[axis / (8 * sizeof(long))] >> axis % (8 * sizeof(long)) & 1;
}

static void tap(int *taps, int finger, int x, int y, const struct input_absinfo *ax,
		const struct input_absinfo *ay)
{
	static const uint32_t palette[] = {0xff5c5c, 0xffb84d, 0xffe66d, 0x5ce08a, 0x4dc3ff, 0xb58cff};
	int px = scale(x, ax, var.xres), py = scale(y, ay, var.yres);
	circle(px, py, color(palette[(*taps)++ % 6]));
	printf("tap %d: finger %d at %d,%d (raw %d,%d)\n", *taps, finger, px, py, x, y);
}

int main(void)
{
	setvbuf(stdout, NULL, _IOLBF, 0);

	fb = open("/dev/fb0", O_RDWR);
	if (fb < 0 || ioctl(fb, FBIOGET_VSCREENINFO, &var) || ioctl(fb, FBIOGET_FSCREENINFO, &fix)) {
		perror("/dev/fb0");
		return 1;
	}
	printf("screen %ux%u, %u bits, line %u bytes, memory %u, r%u g%u b%u a%u/%u\n",
	       var.xres, var.yres, var.bits_per_pixel, fix.line_length, fix.smem_len,
	       var.red.offset, var.green.offset, var.blue.offset, var.transp.offset, var.transp.length);
	if (var.bits_per_pixel != 32)
		return 1;
	pixels = mmap(NULL, fix.smem_len, PROT_READ | PROT_WRITE, MAP_SHARED, fb, 0);
	if (pixels == MAP_FAILED) {
		perror("mmap");
		return 1;
	}

	struct pollfd in[3] = {
		{open_input("mtk-tpd", "silead_ts"), POLLIN, 0},
		{open_input("mtk-kpd", "mt6779-keypad"), POLLIN, 0},
		{open_input("mtk-pmic-keys", "mtk-pmic-keys"), POLLIN, 0},	/* new kernel only */
	};
	struct input_absinfo ax, ay;
	if (in[0].fd < 0 || ioctl(in[0].fd, EVIOCGABS(ABS_MT_POSITION_X), &ax) ||
	    ioctl(in[0].fd, EVIOCGABS(ABS_MT_POSITION_Y), &ay)) {
		perror("touch");
		return 1;
	}
	printf("touch x %d..%d, y %d..%d\n", ax.minimum, ax.maximum, ay.minimum, ay.maximum);

	/* Keep the text console from drawing over us. The stock kernel has none. The
	 * messages can still be read from /dev/vcs1. */
	int console = open("/dev/tty0", O_RDWR | O_NOCTTY);
	if (console >= 0 && ioctl(console, KDSETMODE, KD_GRAPHICS))
		perror("/dev/tty0");
	clear();
	write_file("/sys/class/leds/lcd-backlight/brightness", "160");		/* of 255 */
	write_file("/sys/class/backlight/backlight/brightness", "400");		/* of 1023 */
	puts("ready");

	/* Drivers report fingers in one of two ways. The old way lists every finger in
	 * each report, with SYN_MT_REPORT after each one; a finger that was not in the
	 * previous report is a new tap. The new way names a slot and says only what
	 * changed; a tracking number other than -1 starts a new tap. */
	int slots = has_axis(in[0].fd, ABS_MT_SLOT);
	int before[MAX_FINGERS] = {0}, now[MAX_FINGERS] = {0};
	int fx[MAX_FINGERS] = {0}, fy[MAX_FINGERS] = {0};
	int id = 0, x = -1, y = -1, taps = 0;
	while (poll(in, 3, -1) > 0 || errno == EINTR) {
		struct input_event e;
		for (int i = 1; i < 3; i++)
			if (in[i].revents & POLLIN && read(in[i].fd, &e, sizeof e) == sizeof e &&
			    e.type == EV_KEY && e.value == 1 &&
			    (e.code == KEY_VOLUMEUP || e.code == KEY_VOLUMEDOWN)) {
				puts("clear");
				clear();
			}
		if (!(in[0].revents & POLLIN) || read(in[0].fd, &e, sizeof e) != sizeof e)
			continue;
		if (slots) {
			if (e.type == EV_ABS && e.code == ABS_MT_SLOT)
				id = e.value >= 0 && e.value < MAX_FINGERS ? e.value : 0;
			else if (e.type == EV_ABS && e.code == ABS_MT_TRACKING_ID)
				now[id] = e.value >= 0;
			else if (e.type == EV_ABS && e.code == ABS_MT_POSITION_X)
				fx[id] = e.value;
			else if (e.type == EV_ABS && e.code == ABS_MT_POSITION_Y)
				fy[id] = e.value;
			else if (e.type == EV_SYN && e.code == SYN_REPORT)
				for (int i = 0; i < MAX_FINGERS; i++) {
					if (now[i])
						tap(&taps, i, fx[i], fy[i], &ax, &ay);
					now[i] = 0;
				}
			continue;
		}
		if (e.type == EV_ABS && e.code == ABS_MT_TRACKING_ID) {
			id = e.value;
		} else if (e.type == EV_ABS && e.code == ABS_MT_POSITION_X) {
			x = e.value;
		} else if (e.type == EV_ABS && e.code == ABS_MT_POSITION_Y) {
			y = e.value;
		} else if (e.type == EV_SYN && e.code == SYN_MT_REPORT) {
			if (x >= 0 && y >= 0 && id >= 0 && id < MAX_FINGERS) {
				now[id] = 1;
				if (!before[id])
					tap(&taps, id, x, y, &ax, &ay);
			}
			id = 0;
			x = y = -1;
		} else if (e.type == EV_SYN && e.code == SYN_REPORT) {
			memcpy(before, now, sizeof before);
			memset(now, 0, sizeof now);
		}
	}
	return 0;
}
